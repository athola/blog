//! Published posts for programs: feeds, the sitemap and Markdown sources.

use app::db::{self, Database, published_posts, query_with_retry};
use app::types::{Post, SITE_URL, Timestamp};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse as _, Redirect, Response};
use chrono::DateTime;
use core::fmt::{self, Write as _};
use markdown::process_markdown;
use rss::extension::dublincore::DublinCoreExtensionBuilder;
use rss::{ChannelBuilder, GuidBuilder, Item, ItemBuilder};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use surrealdb::types::SurrealValue;

/// Posts in a feed. Readers have the older ones already.
const FEED_POSTS: usize = 50;

/// Answers with a document that may be a few minutes old, or says that `what`
/// is not available. Database errors are in the log already.
fn document(what: &str, content_type: &'static str, body: Result<String, db::Error>) -> Response {
    match body {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "public, max-age=300"),
            ],
            body,
        )
            .into_response(),
        Err(_) => unavailable(what),
    }
}

fn unavailable(what: &str) -> Response {
    let text = format!("{what} is not available at the moment. Try again later.");
    (StatusCode::SERVICE_UNAVAILABLE, text).into_response()
}

/// Removes the characters that XML doesn't allow, not even escaped. One of them
/// would make a whole feed unreadable.
fn xml_text(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'))
        .collect()
}

/// Makes text safe to put into an element or attribute.
fn escape_xml(text: &str) -> String {
    let text = xml_text(text);
    let mut output = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(c),
        }
    }
    output
}

fn post_url(slug: &str) -> String {
    format!("{SITE_URL}/post/{slug}")
}

/// The text of a post as HTML, or `None`, with a line in the log, if it can't be
/// rendered. One bad post must not take the others out of a feed.
fn html(post: &Post) -> Option<String> {
    process_markdown(&post.body)
        .inspect_err(|error| {
            tracing::error!(slug = post.slug, %error, "Post left out of a feed: bad Markdown");
        })
        .ok()
}

/// A feed and the posts it was made from.
type Rendered = Mutex<Option<(Vec<Post>, String)>>;

/// Renders a feed, unless the last one was made from the same posts. Formulas
/// and code take long, and readers ask all day.
fn rendered(last: &Rendered, posts: Vec<Post>, render: fn(&[Post]) -> String) -> String {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    match &*last {
        Some((same, text)) if *same == posts => text.clone(),
        _ => {
            let text = render(&posts);
            *last = Some((posts, text.clone()));
            text
        }
    }
}

/// GET /rss.xml, /feed/rss.xml and /rss
pub async fn rss_handler(State(db): State<Database>) -> Response {
    let posts = published_posts(&db.current(), &[], Some(FEED_POSTS)).await;
    static LAST: Rendered = Mutex::new(None);
    let body = posts.map(|posts| rendered(&LAST, posts, rss));
    document("The feed", "application/rss+xml", body)
}

fn rss(posts: &[Post]) -> String {
    let namespace = ("dc", "http://purl.org/dc/elements/1.1/");
    ChannelBuilder::default()
        .title("alexthola")
        .link(SITE_URL)
        .description("Alex Thola's Blog \u{2013} Tech Insights & Consulting")
        .namespaces(BTreeMap::from(
            [namespace].map(|(k, v)| (k.into(), v.into())),
        ))
        .items(posts.iter().filter_map(rss_item).collect::<Vec<_>>())
        .build()
        .to_string()
}

fn rss_item(post: &Post) -> Option<Item> {
    let published = DateTime::parse_from_rfc3339(&post.created_at)
        .inspect_err(|error| {
            tracing::error!(slug = post.slug, %error, "Post left out of a feed: bad date");
        })
        .ok()?;
    let url = post_url(&post.slug);
    // RSS has a field for the author, but it is for an email address.
    let creator = DublinCoreExtensionBuilder::default()
        .creators(vec![xml_text(&post.author.name)])
        .build();
    Some(
        ItemBuilder::default()
            .title(xml_text(&post.title))
            .link(url.clone())
            .guid(GuidBuilder::default().value(url).permalink(true).build())
            .description(xml_text(&html(post)?))
            .pub_date(published.to_rfc2822())
            .dublin_core_ext(creator)
            .build(),
    )
}

/// GET /feed/feed.xml
pub async fn atom_handler(State(db): State<Database>) -> Response {
    let posts = published_posts(&db.current(), &[], Some(FEED_POSTS)).await;
    static LAST: Rendered = Mutex::new(None);
    let body = posts.map(|posts| {
        rendered(&LAST, posts, |posts| {
            atom(posts).expect("a String can be written to")
        })
    });
    document("The feed", "application/atom+xml; charset=utf-8", body)
}

fn atom(posts: &[Post]) -> Result<String, fmt::Error> {
    // The latest edit, not the latest post, or readers would miss edits.
    let updated = posts
        .iter()
        .map(|post| post.updated_at.to_string())
        .max()
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());
    let mut feed = String::new();
    write!(
        feed,
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:base="{SITE_URL}/">
  <title>alexthola</title>
  <subtitle>Tech Insights &amp; Consulting from Alex Thola</subtitle>
  <id>{SITE_URL}/</id>
  <link href="{SITE_URL}/" rel="alternate"/>
  <link href="{SITE_URL}/feed/feed.xml" rel="self" type="application/atom+xml"/>
  <updated>{}</updated>
  <author><name>Alex Thola</name></author>
"#,
        escape_xml(&updated)
    )?;
    for post in posts {
        let Some(html) = html(post) else {
            continue;
        };
        let url = escape_xml(&post_url(&post.slug));
        write!(
            feed,
            r#"  <entry>
    <title>{}</title>
    <id>{url}</id>
    <link href="{url}" rel="alternate"/>
    <updated>{}</updated>
    <published>{}</published>
    <author><name>{}</name></author>
    <summary>{}</summary>
    <content type="html">{}</content>
  </entry>
"#,
            escape_xml(&post.title),
            escape_xml(&post.updated_at),
            escape_xml(&post.created_at),
            escape_xml(&post.author.name),
            escape_xml(&post.summary),
            escape_xml(&html)
        )?;
    }
    feed.push_str("</feed>\n");
    Ok(feed)
}

/// What the sitemap says about a post.
#[derive(SurrealValue)]
struct SitemapPost {
    slug: String,
    updated_at: Timestamp,
}

/// Pages other than posts, how often they change, and their priority.
const PAGES: [(&str, &str, &str); 9] = [
    ("/", "daily", "0.9"),
    ("/archive", "weekly", "0.7"),
    ("/notes", "daily", "0.7"),
    ("/about", "monthly", "0.6"),
    ("/contact", "weekly", "1.0"),
    ("/references", "weekly", "0.6"),
    ("/colophon", "monthly", "0.4"),
    ("/rss.xml", "daily", "0.5"),
    ("/sitemap.xml", "monthly", "0.5"),
];

/// GET /sitemap.xml
pub async fn sitemap_handler(State(db): State<Database>) -> Response {
    let db = db.current();
    let posts: Result<Vec<SitemapPost>, _> = query_with_retry("sitemap", || async {
        let query = "SELECT slug, updated_at, created_at FROM post
             WHERE is_published = true AND slug != NONE ORDER BY created_at DESC";
        Ok(db.query(query).await?.take(0)?)
    })
    .await;
    let body = posts.map(|posts| sitemap(&posts).expect("a String can be written to"));
    document("The sitemap", "application/xml", body)
}

/// The elements of a `<url>` have a fixed order.
fn sitemap(posts: &[SitemapPost]) -> Result<String, fmt::Error> {
    let mut sitemap = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
"#,
    );
    for (path, frequency, priority) in PAGES {
        writeln!(
            sitemap,
            "<url><loc>{SITE_URL}{path}</loc><changefreq>{frequency}</changefreq>\
             <priority>{priority}</priority></url>"
        )?;
    }
    for post in posts {
        writeln!(
            sitemap,
            "<url><loc>{}</loc><lastmod>{}</lastmod><changefreq>monthly</changefreq>\
             <priority>1.0</priority></url>",
            escape_xml(&post_url(&post.slug)),
            escape_xml(&post.updated_at)
        )?;
    }
    sitemap.push_str("</urlset>\n");
    Ok(sitemap)
}

/// GET /random: leads to a post, another one each time.
pub async fn random_handler(State(db): State<Database>) -> Response {
    let db = db.current();
    let slug: Result<Option<String>, _> = query_with_retry("random_post", || async {
        let query = "SELECT VALUE slug FROM post WHERE is_published = true AND slug != NONE
             ORDER BY rand() LIMIT 1";
        Ok(db.query(query).await?.take(0)?)
    })
    .await;
    let target = match slug {
        Ok(Some(slug)) => format!("/post/{slug}"),
        // With nothing published, the archive says so.
        Ok(None) => "/archive".to_string(),
        Err(_) => return unavailable("A random post"),
    };
    ([(header::CACHE_CONTROL, "no-store")], Redirect::to(&target)).into_response()
}

/// GET /post/{slug}/raw.md: the Markdown source of a post. Not `{slug}.md`,
/// because the router only takes whole segments as parameters.
pub async fn raw_markdown_handler(
    Path(slug): Path<String>,
    State(db): State<Database>,
) -> Response {
    let db = db.current();
    let body: Result<Option<String>, _> = query_with_retry("raw_markdown", || async {
        let query =
            "SELECT VALUE body FROM post WHERE slug = $slug AND is_published = true LIMIT 1";
        let mut result = db.query(query).bind(("slug", slug.clone())).await?;
        Ok(result.take(0)?)
    })
    .await;
    match body {
        Ok(Some(body)) => (
            [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
            body,
        )
            .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "There is no such post.").into_response(),
        Err(_) => unavailable("The post"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::types::Author;

    fn post(slug: &str) -> Post {
        Post {
            title: "Tom & \u{8}Jerry".to_string(),
            summary: "A <summary>".to_string(),
            body: "Some **bold**\u{c} text".to_string(),
            slug: slug.to_string(),
            author: Author {
                name: "Ada".to_string(),
            },
            created_at: "2026-01-01T00:00:00Z".to_string().into(),
            updated_at: "2026-02-01T00:00:00Z".to_string().into(),
            ..Post::default()
        }
    }

    #[test]
    fn a_feed_is_rendered_again_only_for_other_posts() {
        let last = Mutex::new(Some((vec![post("a")], "kept".to_string())));
        assert_eq!(rendered(&last, vec![post("a")], rss), "kept");
        let edited = rendered(&last, vec![post("b")], rss);
        assert_eq!(edited, rss(&[post("b")]));
        assert_eq!(rendered(&last, vec![post("b")], |_| String::new()), edited);
    }

    #[test]
    fn rss_has_what_readers_need() {
        let mut undated = post("undated");
        undated.created_at = String::new().into();
        let feed = rss(&[post("a"), undated, post("b")]);
        let channel = rss::Channel::read_from(feed.as_bytes()).unwrap();
        assert_eq!(channel.items().len(), 2, "a bad post is skipped alone");
        let item = &channel.items()[0];
        assert_eq!(item.title(), Some("Tom & Jerry"));
        assert_eq!(item.link(), Some("https://alexthola.com/post/a"));
        assert!(item.guid().unwrap().is_permalink());
        assert_eq!(item.guid().unwrap().value(), "https://alexthola.com/post/a");
        assert_eq!(item.pub_date(), Some("Thu, 1 Jan 2026 00:00:00 +0000"));
        assert_eq!(item.dublin_core_ext().unwrap().creators(), ["Ada"]);
        assert_eq!(item.author(), None, "that is for an address");
        let description = item.description().unwrap();
        assert!(description.contains("<strong>bold</strong>"));
        assert!(!description.contains('\u{c}'));
    }

    #[test]
    fn atom_shows_the_latest_edit_and_escapes_everything() {
        let mut edited = post("old");
        edited.updated_at = "2026-03-01T00:00:00Z".to_string().into();
        let feed = atom(&[post("new"), edited]).unwrap();
        let (head, entries) = feed.split_once("<entry>").unwrap();
        assert!(head.contains("<updated>2026-03-01T00:00:00Z</updated>"));
        assert!(entries.contains("<title>Tom &amp; Jerry</title>"));
        assert!(entries.contains("<summary>A &lt;summary&gt;</summary>"));
        assert!(entries.contains("&lt;strong&gt;bold&lt;/strong&gt;"));
        assert_eq!(feed.matches("</entry>").count(), 2);
        assert_eq!(atom(&[]), atom(&[]), "an empty feed doesn't change");
    }

    #[test]
    fn sitemap_elements_are_in_the_order_of_the_schema() {
        let posts = [SitemapPost {
            slug: "a&b".to_string(),
            updated_at: "2026-02-01T00:00:00Z".to_string().into(),
        }];
        let sitemap = sitemap(&posts).unwrap();
        assert!(sitemap.contains(
            "<url><loc>https://alexthola.com/post/a&amp;b</loc>\
             <lastmod>2026-02-01T00:00:00Z</lastmod><changefreq>monthly</changefreq>\
             <priority>1.0</priority></url>"
        ));
        assert_eq!(sitemap.matches("<url>").count(), PAGES.len() + 1);
    }

    #[test]
    fn escape_xml_escapes_each_character_once() {
        assert_eq!(escape_xml("<>&\"'"), "&lt;&gt;&amp;&quot;&apos;");
        assert_eq!(escape_xml("&lt;"), "&amp;lt;");
        assert_eq!(escape_xml("a\tb\u{0}\u{1b}\u{ffff}c\n"), "a\tbc\n");
    }

    #[test]
    fn escape_xml_keeps_other_text() {
        for text in ["", "Hello, world! 2026", "Café — “quotes” • 日本語 • 🦀"] {
            assert_eq!(escape_xml(text), text);
        }
    }
}
