//! The board band that opens every page.

use leptos::{
    html::{div, h1, p, section},
    prelude::*,
};

/// A title with an optional line of introduction.
pub fn component(title: impl Into<String>, lead: impl Into<String>) -> impl IntoView {
    let lead = lead.into();
    section()
        .class("board page-head")
        .child(div().class("wrap").child((
            h1().child(title.into()),
            (!lead.is_empty()).then(|| p().class("lead").child(lead)),
        )))
}

/// Holds the band's place while a page loads.
pub fn loading() -> impl IntoView {
    section().class("board page-head").child(
        div().class("wrap").child(
            p().class("lead soft")
                .attr("role", "status")
                .child("Loading"),
        ),
    )
}
