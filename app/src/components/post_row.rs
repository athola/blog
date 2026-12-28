//! A post in a list: date, title, and summary.

use crate::{components::date, types::Post};
use leptos::{
    html::{article, div, h3, p},
    prelude::*,
};
use leptos_router::components::{A, AProps};

/// Renders one post. Lists already grouped by year leave the year out.
pub fn component(post: Post, with_year: bool) -> impl IntoView {
    let title = post.title;
    article().class("entry").child((
        date::component(&post.created_at, with_year),
        div().child((
            h3().child(A(AProps::builder()
                .href(format!("/post/{}", post.slug.unwrap_or_default()))
                .children(ToChildren::to_children(move || title))
                .build())),
            p().class("soft").child(post.summary),
        )),
    ))
}
