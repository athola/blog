//! Toc: in-flow table of contents for long posts.
//!
//! Renders an `<aside>` block listing h2 anchors with mono uppercase
//! "ON THIS PAGE" kicker. Conditional: returns an empty view when fewer
//! than 4 headings are passed (short posts don't need a TOC).
//!
//! Pattern borrowed from posthog.com's in-flow TOC at the top of long
//! blog posts (see docs/design-decisions.md and docs/specification.md §5.6).

use leptos::{
    either::Either,
    html::{aside, h3, li, ol},
    prelude::*,
};

/// One h2 entry in the TOC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocHeading {
    /// Display text of the heading.
    pub text: String,
    /// Anchor id (without `#` prefix).
    pub anchor: String,
}

/// Minimum number of headings required to render the TOC. Posts with fewer
/// headings get no TOC.
const TOC_MIN_HEADINGS: usize = 4;

/// Render the TOC, or an empty view if `headings.len() < TOC_MIN_HEADINGS`.
pub fn component(headings: Vec<TocHeading>) -> impl IntoView {
    if headings.len() < TOC_MIN_HEADINGS {
        return Either::Left(().into_view());
    }

    Either::Right(
        aside()
            .class("hidden md:block border-l-2 border-accent pl-5 my-8 max-w-prose")
            .attr("aria-label", "table of contents")
            .child((
                h3().class("font-mono text-[11px] uppercase tracking-[0.08em] text-ink-3 mb-3")
                    .child("On this page"),
                ol().class("flex flex-col gap-1.5 list-none").child(
                    headings
                        .into_iter()
                        .map(|h| {
                            li().child(
                                leptos::html::a()
                                    .href(format!("#{}", h.anchor))
                                    .class(
                                        "text-ink-2 text-sm hover:text-accent transition-colors no-underline",
                                    )
                                    .child(h.text),
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
            ))
            .into_view(),
    )
}
