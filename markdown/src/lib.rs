//! This crate provides functionality for processing Markdown content, including
//! syntax highlighting for code blocks and KaTeX rendering for math.

use leptos::prelude::ServerFnError;
use pulldown_cmark::html::push_html;
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, TextMergeStream};
use std::sync::LazyLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::html::{IncludeBackground, styled_line_to_highlighted_html};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

/// Element ids the page around a post already uses.
const RESERVED_IDS: [&str; 2] = ["main-content", "toc"];

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

/// KaTeX options for display-mode (block) math, built once on first use.
static DISPLAY_MATH_OPTS: LazyLock<katex::Opts> = LazyLock::new(|| {
    katex::Opts::builder()
        .display_mode(true)
        .build()
        .expect("static katex display options are valid")
});

/// Renders a math event to HTML, falling back to the raw expression rather than
/// panicking the worker thread when KaTeX rejects user-supplied math (undefined
/// commands, unbalanced braces, etc.).
fn process_math_event(event: Event<'_>) -> Event<'_> {
    match event {
        Event::InlineMath(math_exp) => match katex::render(&math_exp) {
            Ok(html) => Event::InlineHtml(CowStr::from(html)),
            Err(_) => Event::InlineHtml(CowStr::from(format!(
                "<code>{}</code>",
                escape_html(&math_exp)
            ))),
        },
        Event::DisplayMath(math_exp) => {
            match katex::render_with_opts(&math_exp, &*DISPLAY_MATH_OPTS) {
                Ok(html) => Event::Html(CowStr::from(html)),
                Err(_) => Event::Html(CowStr::from(format!(
                    "<pre><code>{}</code></pre>",
                    escape_html(&math_exp)
                ))),
            }
        }
        _ => event,
    }
}

/// Minimal HTML escaping for raw text emitted on a renderer fallback path.
fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// An `<img>`. The stylesheet puts `diagram` images on white in both themes.
fn image_html(src: &str, alt: &str) -> String {
    let path = src.split(['?', '#']).next().unwrap_or_default();
    let class = if path.to_lowercase().ends_with(".svg") {
        "diagram"
    } else {
        "picture"
    };
    format!(
        r#"<img src="{}" class="{class}" alt="{}">"#,
        escape_html(src),
        escape_html(alt)
    )
}

/// Turns heading text into an element id that is not in `taken`.
fn unique_anchor(title: &str, taken: &[String]) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let base = if words.is_empty() {
        "section".to_string()
    } else {
        words.join("-")
    };
    let mut anchor = base.clone();
    let mut copy = 2;
    while taken.contains(&anchor) {
        anchor = format!("{base}-{copy}");
        copy += 1;
    }
    anchor
}

/// Syntax-highlights a single fenced code block into inline-styled HTML.
fn highlight_code_block(content: &str, language: &str) -> Result<String, ServerFnError> {
    let ps = &*SYNTAXES;
    let syntax = ps
        .find_syntax_by_token(language)
        .unwrap_or_else(|| ps.find_syntax_plain_text());
    let mut h = HighlightLines::new(syntax, &THEMES.themes["base16-eighties.dark"]);

    // Pre-allocate capacity to avoid reallocations
    let mut highlighted_html = String::with_capacity(content.len() * 3);
    highlighted_html.push_str("<pre><code>");

    // Some grammars only end a comment at the line break, so it must be kept.
    for line in LinesWithEndings::from(content) {
        let ranges = h.highlight_line(line, ps)?;
        let escaped = styled_line_to_highlighted_html(&ranges, IncludeBackground::No)?;
        // The theme's comment gray is too faint to read on the code background.
        highlighted_html.push_str(&escaped.replace("#747369", "#a9b1d3"));
    }
    highlighted_html.push_str("</code></pre>");

    Ok(highlighted_html)
}

pub fn process_markdown(markdown: &str) -> Result<String, ServerFnError> {
    // Configure pulldown-cmark parser.
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_MATH);

    let parser = Parser::new_ext(markdown, options);

    let mut events = Vec::new();
    let mut code_block_language: Option<String> = None;
    let mut code_block_content = String::new();
    let mut in_code_block = false;
    // The address of the open image, and its description so far.
    let mut image: Option<(String, String)> = None;
    // Where the open paragraph started in `events`.
    let mut paragraph = None;
    // Where the open heading started in `events`, and its text so far.
    let mut heading: Option<(usize, String)> = None;
    let mut anchors = RESERVED_IDS.map(str::to_owned).to_vec();

    for event in TextMergeStream::new(parser) {
        match event {
            Event::End(TagEnd::Image) => {
                if let Some((src, alt)) = image.take() {
                    events.push(Event::InlineHtml(image_html(&src, &alt).into()));
                }
            }
            Event::Text(text) | Event::Code(text) if image.is_some() => {
                if let Some((_, alt)) = &mut image {
                    alt.push_str(&text);
                }
            }
            _ if image.is_some() => {}
            Event::Start(Tag::Image { dest_url, .. }) => {
                image = Some((dest_url.into_string(), String::new()));
            }
            Event::Start(Tag::Paragraph) => {
                paragraph = Some(events.len());
                events.push(event);
            }
            Event::End(TagEnd::Paragraph) => {
                // An image alone in its paragraph becomes a figure.
                let alone = paragraph.take().is_some_and(|start| {
                    events.len() == start + 2
                        && matches!(&events[start + 1], Event::InlineHtml(html) if html.starts_with("<img "))
                });
                if alone && let Some(Event::InlineHtml(img)) = events.pop() {
                    events.pop();
                    events.push(Event::Html(format!("<figure>{img}</figure>\n").into()));
                } else {
                    events.push(event);
                }
            }
            Event::TaskListMarker(done) => {
                let (checked, label) = if done {
                    (" checked", "Done")
                } else {
                    ("", "Not done")
                };
                events.push(Event::InlineHtml(
                    format!(r#"<input type="checkbox" disabled{checked} aria-label="{label}">"#)
                        .into(),
                ));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                code_block_content.clear();
                code_block_language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        let lang = info.split_whitespace().next().unwrap_or("").to_owned();
                        Some(lang)
                    }
                    CodeBlockKind::Indented => None,
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                let language = code_block_language.as_deref().unwrap_or("plaintext");

                let highlighted_html = highlight_code_block(&code_block_content, language)?;
                events.push(Event::Html(CowStr::from(highlighted_html)));
                code_block_language = None;
            }
            Event::Text(text) => {
                if in_code_block {
                    code_block_content.push_str(&text);
                } else {
                    if let Some((_, title)) = &mut heading {
                        title.push_str(&text);
                    }
                    events.push(Event::Text(text));
                }
            }
            Event::Code(text) => {
                if let Some((_, title)) = &mut heading {
                    title.push_str(&text);
                }
                events.push(Event::Code(text));
            }
            Event::Start(tag @ Tag::Heading { .. }) => {
                heading = Some((events.len(), String::new()));
                events.push(Event::Start(tag));
            }
            Event::End(TagEnd::Heading(level)) => {
                if let Some((start, title)) = heading.take()
                    && let Event::Start(Tag::Heading { id, .. }) = &mut events[start]
                {
                    let anchor = unique_anchor(&title, &anchors);
                    *id = Some(CowStr::from(anchor.clone()));
                    anchors.push(anchor);
                }
                events.push(Event::End(TagEnd::Heading(level)));
            }
            other => {
                let processed = process_math_event(other);
                events.push(processed);
            }
        }
    }

    let mut html_output = String::new();
    push_html(&mut html_output, events.into_iter());

    Ok(html_output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_markdown_basic() {
        let markdown = "# Hello World\n\nThis is a test.";
        let html = process_markdown(markdown).unwrap();
        assert!(html.contains("<h1"));
        assert!(html.contains("Hello World"));
        assert!(html.contains("<p"));
        assert!(html.contains("This is a test"));
    }

    #[test]
    fn test_process_markdown_code_block() {
        let markdown = "```rust\nfn main() {\n    println!(\"Hello, world!\");\n}\n```";
        let html = process_markdown(markdown).unwrap();
        assert!(html.contains("<pre"));
        assert!(html.contains("<code"));
        assert!(html.contains("main"));
    }

    #[test]
    fn test_process_markdown_empty() {
        let markdown = "";
        let html = process_markdown(markdown).unwrap();
        assert!(html.is_empty() || html.trim().is_empty());
    }

    #[test]
    fn test_process_markdown_math() {
        let markdown = "This is inline math: $x^2$\n\n$$\\int_0^1 x \\, dx$$";
        let html = process_markdown(markdown).unwrap();
        // KaTeX wraps successful renders in `<span class="katex">`; asserting on
        // that marker proves the math was actually rendered rather than passed
        // through as raw text via the fallback path.
        assert!(
            html.contains("katex"),
            "expected KaTeX-rendered output, got: {html}"
        );
    }

    #[test]
    fn test_process_markdown_malformed_math_does_not_panic() {
        // An undefined KaTeX control sequence makes katex::render return Err.
        // The renderer must degrade gracefully (raw expression preserved),
        // not panic the worker thread on user-supplied post content.
        let markdown = "inline $\\undefinedcmd{x}$ and block $$\\undefinedcmd{y}$$";
        let html = process_markdown(markdown).expect("malformed math must not error the page");
        assert!(
            html.contains("undefinedcmd"),
            "raw expression should survive as fallback, got: {html}"
        );
    }

    #[test]
    fn test_markdown_formatting() {
        let markdown = "**bold** and *italic*";
        let html = process_markdown(markdown).unwrap();
        // pulldown-cmark emits semantic tags (`<strong>`/`<em>`), never the
        // legacy `<b>`/`<i>` forms, so assert on the exact expected output.
        assert!(html.contains("<strong>bold</strong>"), "got: {html}");
        assert!(html.contains("<em>italic</em>"), "got: {html}");
    }

    #[test]
    fn images_keep_their_description() {
        for (markdown, expected) in [
            (
                "![A *red* cat](photo.png)",
                r#"<figure><img src="photo.png" class="picture" alt="A red cat"></figure>"#,
            ),
            (
                r#"![Say "hi"](plan.SVG?v=2 "Title")"#,
                r#"<figure><img src="plan.SVG?v=2" class="diagram" alt="Say &quot;hi&quot;"></figure>"#,
            ),
            (
                "Build: ![passing](badge.png) today",
                r#"<p>Build: <img src="badge.png" class="picture" alt="passing"> today</p>"#,
            ),
        ] {
            assert_eq!(process_markdown(markdown).unwrap().trim(), expected);
        }
        let code = process_markdown("`![x](a.png)`").unwrap();
        assert!(!code.contains("<img"), "{code}");
    }

    #[test]
    fn a_comment_ends_with_its_line() {
        let html = process_markdown("```python\n# note\nx = 1\n```").unwrap();
        let after = html.split("note").nth(1).unwrap();
        assert!(after.contains("</span><span"), "{html}");
        assert_eq!(html.lines().count(), 3, "{html}");
    }

    #[test]
    fn task_list_checkboxes_are_named() {
        let html = process_markdown("- [x] one\n- [ ] two").unwrap();
        assert!(
            html.contains(r#"disabled checked aria-label="Done">"#),
            "{html}"
        );
        assert!(
            html.contains(r#"disabled aria-label="Not done">"#),
            "{html}"
        );
    }

    #[test]
    fn headings_get_unique_anchors() {
        let html =
            process_markdown("## Why `cargo` *fails*\n\n## Notes\n\n### Notes\n\n## ???\n\n## Toc")
                .unwrap();
        for id in ["why-cargo-fails", "notes", "notes-2", "section", "toc-2"] {
            assert!(html.contains(&format!(r#"id="{id}""#)), "{id}: {html}");
        }
    }
}
