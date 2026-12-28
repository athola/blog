//! A single post.

use leptos::{
    html::{a, article, div, h1, img, p, script, section},
    prelude::*,
};
use leptos_meta::{Link, LinkProps, Title, TitleProps};
use leptos_router::hooks::use_params_map;

use crate::{
    api::{increment_views, select_post},
    components::{
        date, figure, load_failed, not_found, page_head,
        toc::{self, TocHeading},
    },
    types::Post,
};

/// Renders the /post/:slug route.
pub fn component() -> impl IntoView {
    let params = use_params_map();
    let slug = Memo::new(move |_| params.with(|params| params.get("slug").unwrap_or_default()));
    let post = Resource::new_blocking(move || slug.get(), select_post);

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

    Suspense(
        SuspenseProps::builder()
            .fallback(page_head::loading)
            .children(TypedChildren::to_children(move || {
                move || {
                    post.get().map(|post| match post {
                        Ok(post) => page(post).into_any(),
                        Err(ServerFnError::Request(_)) => not_found::component().into_any(),
                        Err(_) => (
                            page_head::component("Something went wrong", ""),
                            div().class("wrap page").child(load_failed("This post")),
                        )
                            .into_any(),
                    })
                }
            }))
            .build(),
    )
}

fn page(post: Post) -> impl IntoView {
    let slug = post.slug.clone().unwrap_or_default();
    let headings = extract_h2_headings(&post.body);
    let jsonld = build_article_jsonld(&post, &slug);
    let read_time = match post.read_time {
        0 => String::new(),
        1 => ", 1 minute to read".to_string(),
        minutes => format!(", {minutes} minutes to read"),
    };
    let topics = post
        .tags
        .iter()
        .map(|tag| {
            a().href(format!("/archive?tag={tag}"))
                .class("link")
                .child(tag.clone())
        })
        .collect::<Vec<_>>();

    article().child((
        Title(TitleProps::builder().text(post.title.clone()).build()),
        // Lets agents and feed readers find the source.
        Link(
            LinkProps::builder()
                .rel("alternate")
                .type_("text/markdown")
                .href(format!("/post/{slug}/raw.md"))
                .build(),
        ),
        Link(
            LinkProps::builder()
                .rel("canonical")
                .href(format!("https://alexthola.com/post/{slug}"))
                .build(),
        ),
        script()
            .attr("type", "application/ld+json")
            .inner_html(jsonld),
        section()
            .class("board page-head")
            .child(div().class("wrap").child((
                div().class("text").child((
                    h1().child(post.title.clone()),
                    p().class("ui soft meta").child((
                        format!("{}, ", post.author.name),
                        date::component(&post.created_at, true),
                        read_time,
                    )),
                    div().class("topics ui mt-2").child(topics),
                )),
                figure::component(figure::for_slug(&slug)),
            ))),
        div().class("wrap page post-columns").child((
            div().child((
                post.header_image
                    .map(|image| img().alt("").class("w-full h-auto mb-10").src(image)),
                div().class("prose").inner_html(post.body),
                div().class("post-foot ui").child((
                    p().child((
                        "Questions or corrections? ",
                        a().href("/contact")
                            .class("link")
                            .child("Send me a message"),
                        ".",
                    )),
                    p().child((
                        "This post is also available as ",
                        a().href(format!("/post/{slug}/raw.md"))
                            .rel("external")
                            .class("link")
                            .child("plain Markdown"),
                        ".",
                    )),
                )),
            )),
            toc::component(headings),
        )),
    ))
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

/// Crude tag stripper for headings (handles `<em>foo</em>` and similar).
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
    out.trim().to_string()
}

/// Builds Schema.org Article JSON-LD for a post page.
fn build_article_jsonld(post: &Post, slug: &str) -> String {
    let post_url = format!("https://alexthola.com/post/{}", slug);
    let image = post
        .header_image
        .clone()
        .unwrap_or_else(|| "https://alexthola.com/public/rust_color.webp".to_string());
    format!(
        r#"{{"@context":"https://schema.org","@type":"Article","headline":"{}","description":"{}","image":"{}","datePublished":"{}","dateModified":"{}","author":{{"@type":"Person","name":"{}","url":"https://alexthola.com/about"}},"publisher":{{"@type":"Person","name":"Alex Thola"}},"mainEntityOfPage":{{"@type":"WebPage","@id":"{}"}}}}"#,
        json_escape(&post.title),
        json_escape(&post.summary),
        json_escape(&image),
        json_escape(&post.created_at),
        json_escape(&post.updated_at),
        json_escape(&post.author.name),
        post_url,
    )
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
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
    fn test_json_escape_basic() {
        assert_eq!(json_escape("plain"), "plain");
        assert_eq!(json_escape(r#"with "quotes""#), r#"with \"quotes\""#);
        assert_eq!(json_escape("back\\slash"), "back\\\\slash");
        assert_eq!(json_escape("with\nnewline"), "with\\nnewline");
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
