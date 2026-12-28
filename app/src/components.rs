//! Pieces shared between pages.

pub mod date;
pub mod figure;
pub mod footer;
pub mod header;
pub mod not_found;
pub mod page_head;
pub mod post_row;
pub mod toc;

use leptos::{html::p, prelude::*};

/// Shown in place of content that failed to load.
pub fn load_failed(what: &str) -> AnyView {
    p().class("notice")
        .attr("role", "alert")
        .child(format!("{what} didn't load. Reload the page to try again."))
        .into_any()
}
