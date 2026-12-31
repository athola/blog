//! This crate provides functionality for processing Markdown content, including
//! syntax highlighting for code blocks and KaTeX rendering for math.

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

/// Renders math. A formula that KaTeX rejects is shown as it was written.
fn render_math(event: Event<'_>) -> Event<'_> {
    let (html, formula) = match event {
        Event::InlineMath(formula) => (katex::render(&formula), formula),
        Event::DisplayMath(formula) => {
            let html = katex::render_with_opts(&formula, &*DISPLAY_MATH_OPTS);
            (html, formula)
        }
        _ => return event,
    };
    match html {
        Ok(html) => Event::InlineHtml(html.into()),
        Err(error) => {
            tracing::warn!(%formula, %error, "Formula shown as written");
            Event::Code(formula)
        }
    }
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
fn highlight_code_block(content: &str, language: &str) -> Result<String, syntect::Error> {
    let ps = &*SYNTAXES;
    let syntax = ps
        .find_syntax_by_token(language)
        .unwrap_or_else(|| ps.find_syntax_plain_text());
    let mut h = HighlightLines::new(syntax, &THEMES.themes["base16-eighties.dark"]);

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

/// Renders Markdown as HTML.
///
/// # Errors
///
/// Fails if a syntax definition used to highlight code is broken.
pub fn process_markdown(markdown: &str) -> Result<String, syntect::Error> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_MATH);

    let parser = Parser::new_ext(markdown, options);

    let mut events = Vec::new();
    // The language of the open code block, and its text so far.
    let mut code_block: Option<(String, String)> = None;
    let mut in_image = false;
    // Where the open heading started in `events`, and its text so far.
    let mut heading: Option<(usize, String)> = None;
    let mut anchors = RESERVED_IDS.map(str::to_owned).to_vec();

    for event in TextMergeStream::new(parser) {
        match event {
            // What is in an image becomes its description, which has no markup.
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => {
                in_image = !in_image;
                events.push(event);
            }
            _ if in_image => events.push(event),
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
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next(),
                    CodeBlockKind::Indented => None,
                };
                code_block = Some((language.unwrap_or_default().to_owned(), String::new()));
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((language, code)) = code_block.take() {
                    let html = highlight_code_block(&code, &language)?;
                    events.push(Event::Html(html.into()));
                }
            }
            Event::Text(text) => {
                if let Some((_, code)) = &mut code_block {
                    code.push_str(&text);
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
                    && let Event::Start(Tag::Heading { id, attrs, .. }) = &mut events[start]
                {
                    let anchor = unique_anchor(&title, &anchors);
                    *id = Some(CowStr::from(anchor.clone()));
                    anchors.push(anchor);
                    // For the table of contents. The heading itself may hold a
                    // formula, whose HTML says everything three times.
                    attrs.push(("data-title".into(), Some(title.into())));
                }
                events.push(Event::End(TagEnd::Heading(level)));
            }
            other => {
                if let (Some((_, title)), Event::InlineMath(formula)) = (&mut heading, &other) {
                    title.push_str(formula);
                }
                events.push(render_math(other));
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
        assert!(html.contains("<pre><code><span style=\"color:"), "{html}");
        assert!(html.contains("main"));
    }

    #[test]
    fn test_process_markdown_empty() {
        let markdown = "";
        let html = process_markdown(markdown).unwrap();
        assert!(html.is_empty() || html.trim().is_empty());
    }

    #[test]
    fn math_is_rendered_inline_and_as_a_block() {
        let inline = process_markdown("Take $x^2$ here").unwrap();
        assert!(inline.contains(r#"<span class="katex">"#), "{inline}");
        assert!(!inline.contains("katex-display"), "{inline}");
        let block = process_markdown(r"$$\int_0^1 x \, dx$$").unwrap();
        assert!(block.contains("katex-display"), "{block}");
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
                r#"<p><img src="photo.png" alt="A red cat" /></p>"#,
            ),
            (
                r#"![Say "hi"](plan.SVG?v=2 "Title")"#,
                r#"<p><img src="plan.SVG?v=2" alt="Say &quot;hi&quot;" title="Title" /></p>"#,
            ),
            (
                "![Graph of $x^2$ and `y`](graph.svg)",
                r#"<p><img src="graph.svg" alt="Graph of $x^2$ and y" /></p>"#,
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
