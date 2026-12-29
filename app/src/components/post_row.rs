//! Posts in lists.

use crate::{
    components::{date, figure, topic_links},
    types::PostCard,
};
use leptos::{
    html::{a, article, div, h3, p, strong},
    prelude::*,
};

fn address(post: &PostCard) -> String {
    format!("/post/{}", post.slug)
}

/// A full-width row. Lists already grouped by year leave the year out.
pub fn component(post: PostCard, with_year: bool) -> impl IntoView {
    let href = address(&post);
    article().class("row").child((
        figure::plate(&post.slug),
        div().child((
            h3().child(a().href(href).child(post.title)),
            p().child(post.summary),
        )),
        p().class("row-topics").child(topic_links(&post.tags)),
        div().class("row-date").child((
            date::component(&post.created_at, with_year),
            (post.read_time > 0).then(|| p().child(format!("{} min read", post.read_time))),
        )),
    ))
}

/// A new post: figure, title, summary and date.
pub fn new(post: PostCard) -> impl IntoView {
    let href = address(&post);
    article().class("new").child((
        figure::plate(&post.slug),
        div().child((
            h3().child(a().href(href).child(post.title)),
            p().class("soft").child(post.summary),
            date::component(&post.created_at, true),
        )),
    ))
}

/// A tile in a topic's section of the catalog.
pub fn tile(post: PostCard) -> impl IntoView {
    a().href(address(&post))
        .class("tile")
        .child((figure::plate(&post.slug), strong().child(post.title)))
}
