//! Site footer: copyright, profiles, feeds, and the colophon.

use chrono::{Datelike as _, Utc};
use leptos::{
    html::{a, div, footer, li, p, ul},
    prelude::*,
};

const LINKS: [(&str, &str); 6] = [
    ("https://github.com/athola", "GitHub"),
    ("https://www.linkedin.com/in/alexthola", "LinkedIn"),
    ("https://x.com/alexthola", "X"),
    ("/feed/rss.xml", "RSS"),
    ("/feed/feed.xml", "Atom"),
    ("/colophon", "Colophon"),
];

/// Renders the footer.
pub fn component() -> impl IntoView {
    footer().class("site-footer ui").child(
        div().class("wrap").child((
            p().class("soft")
                .child(format!("© 2024–{} Alex Thola", Utc::now().year())),
            ul().child(Vec::from(LINKS.map(|(href, label)| {
                let link = a().href(href).child(label);
                // Without this the router treats a feed as a page.
                let is_feed = href.starts_with("/feed/");
                li().child(link.attr("rel", is_feed.then_some("external")))
            }))),
        )),
    )
}
