//! A single post.

use leptos::{
    html::{a, article, div, h1, h2, img, li, p, script, section, ul},
    prelude::*,
};
use leptos_meta::{Link, LinkProps, Meta, MetaProps, Title, TitleProps};
use leptos_router::hooks::use_params_map;
use serde_json::json;

use crate::{
    api::{POST_NOT_FOUND, increment_views, select_post, select_post_cards},
    components::{
        date, figure, load_failed, not_found, page_head,
        toc::{self, TocHeading},
        topic_href, topic_links, when_loaded,
    },
    types::{Post, PostCard, SITE_URL},
};

/// Other posts on the same topic listed below a post.
const RELATED_POSTS: usize = 4;

/// Renders the /post/:slug route.
pub fn component() -> impl IntoView {
    let params = use_params_map();
    let slug = Memo::new(move |_| params.with(|params| params.get("slug").unwrap_or_default()));
    let post = Resource::new_blocking(move || slug.get(), select_post);
    let others = Resource::new_blocking(
        || (),
        |()| async { select_post_cards().await.unwrap_or_default() },
    );

    let _increment_view = Action::new(move |id: &String| {
        let id = id.clone();
        async move {
            let _ = increment_views(id).await;
        }
    });
    Effect::new(move |_| {
        #[cfg(not(debug_assertions))]
        if let Some(Ok(post)) = post.get() {
            _increment_view.dispatch(format!("{:?}", post.id));
        }
    });

    when_loaded(move || {
        let (post, others) = (post.get()?, others.get()?);
        Some(match post {
            Ok(post) => page(post, others).into_any(),
            Err(ServerFnError::Request(message)) if message == POST_NOT_FOUND => {
                not_found::component().into_any()
            }
            // Including when the network is down.
            Err(_) => (
                Title(
                    TitleProps::builder()
                        .text("Post not loaded | Alex Thola")
                        .build(),
                ),
                div()
                    .class("page-head")
                    .child(h1().child("Something went wrong")),
                load_failed("This post"),
            )
                .into_any(),
        })
    })
}

fn page(post: Post, others: Vec<PostCard>) -> impl IntoView {
    let slug = post.slug.clone().unwrap_or_default();
    let address = format!("{SITE_URL}/post/{slug}");
    let headings = extract_h2_headings(&post.body);
    let jsonld = build_article_jsonld(&post, &slug);
    let read_time = match post.read_time {
        0 => String::new(),
        1 => ", 1 minute to read".to_string(),
        minutes => format!(", {minutes} minutes to read"),
    };
    let property = |name: &'static str, content: String| {
        Meta(MetaProps::builder().property(name).content(content).build())
    };

    article().child((
        Title(TitleProps::builder().text(post.title.clone()).build()),
        page_head::description(post.summary.clone()),
        property("og:type", "article".to_string()),
        property("og:title", post.title.clone()),
        property("og:description", post.summary),
        property("og:url", address.clone()),
        // Lets agents and feed readers find the source.
        Link(
            LinkProps::builder()
                .rel("alternate")
                .type_("text/markdown")
                .href(format!("/post/{slug}/raw.md"))
                .build(),
        ),
        Link(LinkProps::builder().rel("canonical").href(address).build()),
        script()
            .attr("type", "application/ld+json")
            .inner_html(jsonld),
        div().class("post-head").child((
            div().child((
                h1().child(post.title.clone()),
                p().class("soft").child((
                    format!("{}, ", post.author.name),
                    date::component(&post.created_at, true),
                    read_time,
                    ". ",
                    (!post.tags.is_empty()).then(|| ("Filed under ", topic_links(&post.tags), ".")),
                )),
            )),
            figure::plate(&slug),
        )),
        div()
            .class(if toc::is_needed(&headings) {
                "columns"
            } else {
                ""
            })
            .child((
                toc::component(headings),
                div().child((
                    post.header_image
                        .map(|image| img().alt("").class("header-image").src(image)),
                    div().class("prose").inner_html(post.body),
                    div().class("post-foot").child((
                        related(&post.tags, &slug, others),
                        p().child((
                            "Questions or corrections? ",
                            a().href("/contact").child("Send me a message"),
                            ". This post is also available as ",
                            a().href(format!("/post/{slug}/raw.md"))
                                .rel("external")
                                .child("plain Markdown"),
                            ".",
                        )),
                    )),
                )),
            )),
    ))
}

/// The newest other posts on the first of `tags` that has any.
fn related(tags: &[String], slug: &str, others: Vec<PostCard>) -> Option<impl IntoView + use<>> {
    let (tag, posts) = tags.iter().find_map(|tag| {
        let posts: Vec<_> = others
            .iter()
            .filter(|post| post.slug != slug && post.tags.contains(tag))
            .take(RELATED_POSTS)
            .cloned()
            .collect();
        (!posts.is_empty()).then_some((tag, posts))
    })?;
    Some(
        section().child((
            h2().child(("More about ", a().href(topic_href(tag)).child(tag.clone()))),
            ul().child(
                posts
                    .into_iter()
                    .map(|post| {
                        li().child(a().href(format!("/post/{}", post.slug)).child(post.title))
                    })
                    .collect::<Vec<_>>(),
            ),
        )),
    )
}

/// Finds the `<h2 id="anchor">Text</h2>` elements that the `markdown` crate writes.
fn extract_h2_headings(html: &str) -> Vec<TocHeading> {
    let mut headings = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i + 8 <= bytes.len() {
        // Match <h2 with optional whitespace before id="
        if &bytes[i..i + 3] == b"<h2" {
            let after_h2 = i + 3;
            // Find the closing > of the opening tag
            let close_tag = match html[after_h2..].find('>') {
                Some(p) => after_h2 + p,
                None => break,
            };
            let opening_tag = &html[after_h2..close_tag];
            // Try to extract id="..."
            let anchor = if let Some(id_start) = opening_tag.find("id=\"") {
                let abs_id_start = after_h2 + id_start + 4;
                let rel = &html[abs_id_start..];
                rel.find('"')
                    .map(|end| html[abs_id_start..abs_id_start + end].to_string())
            } else {
                None
            };
            let text_start = close_tag + 1;
            if let Some(end) = html[text_start..].find("</h2>") {
                let raw_text = &html[text_start..text_start + end];
                let text = strip_html_tags(raw_text);
                if let Some(anchor) = anchor {
                    headings.push(TocHeading { text, anchor });
                }
                i = text_start + end + 5;
                continue;
            }
            break;
        }
        i += 1;
    }
    headings
}

/// The text of a heading: without tags, and with the characters that the
/// `markdown` crate escapes put back.
fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    // The ampersand comes last, or "&amp;lt;" would turn into "<".
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&amp;", "&"),
    ]
    .into_iter()
    .fold(out.trim().to_string(), |text, (entity, character)| {
        text.replace(entity, character)
    })
}

/// Builds Schema.org Article JSON-LD for a post page.
fn build_article_jsonld(post: &Post, slug: &str) -> String {
    let mut article = json!({
        "@context": "https://schema.org",
        "@type": "Article",
        "headline": post.title,
        "description": post.summary,
        "datePublished": post.created_at,
        "dateModified": post.updated_at,
        "author": {
            "@type": "Person",
            "name": post.author.name,
            "url": format!("{SITE_URL}/about"),
        },
        "publisher": { "@type": "Person", "name": "Alex Thola" },
        "mainEntityOfPage": {
            "@type": "WebPage",
            "@id": format!("{SITE_URL}/post/{slug}"),
        },
    });
    if let Some(image) = &post.header_image {
        let image = if image.starts_with('/') {
            format!("{SITE_URL}{image}")
        } else {
            image.clone()
        };
        article["image"] = image.into();
    }
    // "</script>" in a title would end the element this is written into.
    article.to_string().replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_h2_with_id() {
        let html = r#"<h2 id="intro">Introduction</h2>
        <p>blah</p>
        <h2 id="next-steps">Next steps</h2>"#;
        let h = extract_h2_headings(html);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].anchor, "intro");
        assert_eq!(h[0].text, "Introduction");
        assert_eq!(h[1].anchor, "next-steps");
    }

    #[test]
    fn test_extract_h2_with_inline_em() {
        let html = r#"<h2 id="why">Why <em>this</em> matters</h2>"#;
        let h = extract_h2_headings(html);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "Why this matters");
    }

    #[test]
    fn test_extract_h2_without_id_skipped() {
        let html = r#"<h2>No anchor</h2><h2 id="ok">Yes anchor</h2>"#;
        let h = extract_h2_headings(html);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].anchor, "ok");
    }

    #[test]
    fn test_strip_html_tags() {
        assert_eq!(strip_html_tags("plain"), "plain");
        assert_eq!(strip_html_tags("<em>foo</em>"), "foo");
        assert_eq!(strip_html_tags("<a href=\"x\">link</a> text"), "link text");
    }

    #[test]
    fn headings_show_characters_not_entities() {
        let html =
            r#"<h2 id="a">Q&amp;A for <code>Vec&lt;T&gt;</code></h2><h2 id="b">&amp;lt;</h2>"#;
        let headings = extract_h2_headings(html);
        assert_eq!(headings[0].text, "Q&A for Vec<T>");
        assert_eq!(headings[1].text, "&lt;");
    }

    #[test]
    fn jsonld_cannot_end_its_script_and_has_absolute_images() {
        let mut post = Post {
            title: r#"</script> "quoted" \"#.to_string(),
            ..Post::default()
        };
        let json = build_article_jsonld(&post, "x");
        assert!(!json.contains('<'), "{json}");
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["headline"], *post.title);
        assert!(parsed.get("image").is_none());

        post.header_image = Some("/public/a.png".to_string());
        assert!(build_article_jsonld(&post, "x").contains("https://alexthola.com/public/a.png"));
    }

    #[test]
    fn test_build_article_jsonld_contains_required_fields() {
        let post = Post {
            title: "Hello".to_string(),
            summary: "A summary".to_string(),
            slug: Some("hello".to_string()),
            created_at: "2026-04-30T00:00:00Z".to_string().into(),
            updated_at: "2026-04-30T00:00:00Z".to_string().into(),
            ..Post::default()
        };
        let json = build_article_jsonld(&post, "hello");
        assert!(json.contains(r#""@type":"Article""#));
        assert!(json.contains(r#""headline":"Hello""#));
        assert!(json.contains(r#""datePublished":"2026-04-30T00:00:00Z""#));
        assert!(json.contains("alexthola.com/post/hello"));
    }
}
