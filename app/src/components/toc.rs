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

/// Renders the contents, or nothing for a post with few sections.
pub fn component(headings: Vec<TocHeading>) -> impl IntoView {
    (headings.len() >= MIN_HEADINGS).then(|| {
        nav().class("toc ui").attr("aria-labelledby", "toc").child((
            h2().attr("id", "toc").child("On this page"),
            ol().class("soft").child(
                headings
                    .into_iter()
                    .map(|heading| {
                        li().child(a().href(format!("#{}", heading.anchor)).child(heading.text))
                    })
                    .collect::<Vec<_>>(),
            ),
        ))
    })
}
