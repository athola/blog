//! The heading that opens a page.

use leptos::{
    html::{div, h1, p},
    prelude::*,
};
use leptos_meta::{Meta, MetaProps};

/// A title with a line of introduction, which search engines get as well.
pub fn component(title: &'static str, lead: &'static str) -> impl IntoView {
    div().class("page-head").child((
        description(lead),
        h1().child(title),
        p().class("lead").child(lead),
    ))
}

/// Describes the page to search engines.
pub fn description(text: impl Into<String>) -> impl IntoView {
    Meta(
        MetaProps::builder()
            .name("description")
            .content(text.into())
            .build(),
    )
}
