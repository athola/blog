//! Page for addresses that lead nowhere.

use crate::components::figure;
use leptos::{
    html::{a, div, h1, p},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

/// Renders the page and, on the server, answers with status 404.
pub fn component() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(http::StatusCode::NOT_FOUND);
    }

    div().class("not-found").child((
        Title(
            TitleProps::builder()
                .text("Page not found | Alex Thola")
                .build(),
        ),
        div().class("page-head").child((
            h1().child("That's not in the catalog"),
            p().class("lead").child((
                "There's no page at this address. It may be mistyped, or the post may have been \
                 renamed. ",
                a().href("/archive").child("All writing"),
                " lists every post.",
            )),
        )),
        figure::incomplete(),
    ))
}
