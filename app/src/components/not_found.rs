//! Page for addresses that lead nowhere.

use crate::components::figure;
use leptos::{
    html::{a, div, h1, p, section},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

/// Renders the page and, on the server, answers with status 404.
pub fn component() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(http::StatusCode::NOT_FOUND);
    }

    section().class("board page-head").child((
        Title(
            TitleProps::builder()
                .text("Page not found | Alex Thola")
                .build(),
        ),
        div().class("wrap").child((
            div().class("text").child((
                h1().child("There's no page at this address"),
                p().class("lead").child((
                    "It may be mistyped, or the post may have been renamed. ",
                    a().href("/archive").class("link").child("All writing"),
                    " lists every post.",
                )),
            )),
            figure::incomplete(figure::E6),
        )),
    ))
}
