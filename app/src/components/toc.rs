//! Table of contents for long posts.

use leptos::{
    html::{a, h2, li, nav, ol},
    prelude::*,
};

/// One section of a post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocHeading {
    /// Heading text.
    pub text: String,
    /// Element id of the heading.
    pub anchor: String,
}

/// Shorter posts do without.
const MIN_HEADINGS: usize = 3;

/// Whether a post has enough sections for a table of contents.
pub fn is_needed(headings: &[TocHeading]) -> bool {
    headings.len() >= MIN_HEADINGS
}

/// Renders the contents, or nothing for a post with few sections.
pub fn component(headings: Vec<TocHeading>) -> impl IntoView {
    is_needed(&headings).then(|| {
        nav()
            .class("rail toc")
            .attr("aria-labelledby", "toc")
            .child((
                h2().attr("id", "toc").child("On this page"),
                ol().child(
                    headings
                        .into_iter()
                        .map(|heading| {
                            // Left to the browser, which moves the keyboard's place too.
                            li().child(
                                a().href(format!("#{}", heading.anchor))
                                    .attr("rel", "external")
                                    .child(heading.text),
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
            ))
    })
}
