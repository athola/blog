//! Pieces shared between pages.

pub mod date;
pub mod figure;
pub mod footer;
pub mod header;
pub mod not_found;
pub mod page_head;
pub mod post_row;
pub mod toc;

use leptos::{
    html::{a, p},
    prelude::*,
};
use leptos_router::location::Url;

/// Shows `view` once the data it reads has arrived.
pub fn when_loaded<V: IntoView + 'static>(
    view: impl Fn() -> Option<V> + Clone + Send + Sync + 'static,
) -> impl IntoView {
    Suspense(
        SuspenseProps::builder()
            .fallback(|| p().class("soft").attr("role", "status").child("Loading"))
            .children(TypedChildren::to_children(move || view))
            .build(),
    )
}

/// Shown in place of content that failed to load. On the server the response
/// also says so, which keeps it out of caches and search results.
pub fn load_failed(what: &str) -> AnyView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(http::StatusCode::SERVICE_UNAVAILABLE);
    }
    p().class("notice")
        .attr("role", "alert")
        .child(format!("{what} didn't load. Reload the page to try again."))
        .into_any()
}

/// Links to the posts about a topic, separated by commas.
pub fn topic_links(tags: &[String]) -> impl IntoView + use<> {
    tags.iter()
        .enumerate()
        .map(|(i, tag)| {
            (
                (i > 0).then_some(", "),
                a().href(topic_href(tag)).child(tag.clone()),
            )
        })
        .collect::<Vec<_>>()
}

/// The address that lists the posts about a topic, which may be named "c++".
pub fn topic_href(tag: &str) -> String {
    format!("/archive?tag={}", Url::escape(tag))
}
