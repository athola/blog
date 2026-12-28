//! Site header: wordmark, navigation, and the theme switch.

use leptos::{
    html::{button, div, header, nav},
    prelude::*,
};
use leptos_router::components::{A, AProps};

const NAV_ITEMS: [(&str, &str); 5] = [
    ("/archive", "Writing"),
    ("/notes", "Notes"),
    ("/references", "Projects"),
    ("/about", "About"),
    ("/contact", "Contact"),
];

/// Runs as an inline handler so the switch works before the app has loaded.
/// The storage key is read by the script in `shell`.
const SWITCH_THEME: &str = "var r=document.documentElement,\
    t=r.dataset.theme==='dark'?'light':'dark';r.dataset.theme=t;\
    try{localStorage.setItem('alexthola-theme',t)}catch(e){}";

/// Renders the header. The router marks the current page's link with
/// `aria-current`, which the stylesheet underlines.
pub fn component() -> impl IntoView {
    header().class("site-header").child(
        div().class("wrap").child((
            div().class("wordmark").child(link("/", "coxeterelement")),
            nav()
                .class("site-nav ui")
                .attr("aria-label", "Main")
                .child(Vec::from(NAV_ITEMS.map(|(href, label)| link(href, label)))),
            button()
                .attr("type", "button")
                .class("theme-toggle")
                .attr("aria-label", "Switch between light and dark")
                .attr("onclick", SWITCH_THEME)
                .child(view! {
                    <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
                        <circle cx="11" cy="11" r="9" fill="none" stroke="currentColor" stroke-width="2"/>
                        <path d="M11 2a9 9 0 0 1 0 18z" fill="currentColor"/>
                    </svg>
                }),
        )),
    )
}

fn link(href: &'static str, label: &'static str) -> AnyView {
    A(AProps::builder()
        .href(href)
        .children(ToChildren::to_children(move || label))
        .build())
    .into_any()
}
