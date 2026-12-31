//! The catalog's cover: name, search, a random post, the theme switch, and the
//! tabs that lead to each page.

use leptos::{
    ev,
    html::{Input, a, button, div, form, header, input, nav},
    prelude::*,
};
use leptos_router::{
    NavigateOptions,
    hooks::{use_location, use_navigate, use_query_map},
    location::Url,
};

const TABS: [(&str, &str); 6] = [
    ("/", "Catalog"),
    ("/archive", "Writing"),
    ("/notes", "Notes"),
    ("/references", "Projects"),
    ("/about", "About"),
    ("/contact", "Contact"),
];

/// Runs as an inline handler so the switch works before the app has loaded.
/// Until it is used, the theme follows the system. The storage key is read by
/// the script in `shell`.
const SWITCH_THEME: &str = "var r=document.documentElement,\
    d=r.dataset.theme||(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'),\
    t=d==='dark'?'light':'dark';r.dataset.theme=t;\
    try{localStorage.setItem('alexthola-theme',t)}catch(e){}";

/// Whether `path` belongs under the tab at `href`.
fn is_under(path: &str, href: &str) -> bool {
    path == href || (href == "/archive" && path.starts_with("/post/"))
}

/// Renders the header.
pub fn component() -> impl IntoView {
    let path = use_location().pathname;
    let tabs = TABS.map(|(href, label)| {
        a().href(href)
            .attr("aria-current", move || {
                path.with(|path| is_under(path, href)).then_some("page")
            })
            .child(label)
    });
    header().class("cover").child((
        div().class("cover-top").child((
            a().href("/").class("wordmark").child("coxeterelement"),
            search(),
            a().href("/random")
                .attr("rel", "external")
                .class("key key-plain")
                .child("Surprise me"),
            button()
                .attr("type", "button")
                .class("theme-switch")
                .attr("aria-label", "Switch between light and dark")
                .attr("onclick", SWITCH_THEME)
                .child(view! {
                    <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
                        <circle cx="11" cy="11" r="9" fill="none" stroke="currentColor" stroke-width="2"/>
                        <path d="M11 2a9 9 0 0 1 0 18z" fill="currentColor"/>
                    </svg>
                }),
        )),
        nav()
            .class("tabs")
            .attr("aria-label", "Main")
            .child(Vec::from(tabs)),
    ))
}

/// Filters the list of posts with every letter. Without JavaScript it is a
/// plain form that leads to the same page.
fn search() -> impl IntoView {
    let query = use_query_map();
    let query = Memo::new(move |_| query.with(|query| query.get("q").unwrap_or_default()));
    let path = use_location().pathname;
    let navigate = use_navigate();
    let field = NodeRef::<Input>::new();

    // The address may change by other means, such as the back button. While the
    // reader is typing it only follows, and must not undo what they typed since.
    // On other pages there is no search to follow.
    Effect::new(move |_| {
        let query = query.get();
        let searching = path.get() == "/archive";
        if let Some(field) = field.get() {
            let typing = document()
                .active_element()
                .is_some_and(|active| active == **field);
            if !(typing && searching) {
                field.set_value(&query);
            }
        }
    });

    let search = move |text: &str| {
        let to = match text.trim() {
            "" => "/archive".to_string(),
            text => format!("/archive?q={}", Url::escape(text)),
        };
        let options = NavigateOptions {
            // One step back leaves the search, however many letters it had.
            replace: !query.get_untracked().is_empty(),
            scroll: false,
            ..NavigateOptions::default()
        };
        navigate(&to, options);
    };
    let search_again = search.clone();

    form()
        .class("search")
        .attr("role", "search")
        .attr("action", "/archive")
        .on(ev::submit, move |event| {
            event.prevent_default();
            if let Some(field) = field.get_untracked() {
                search_again(&field.value());
            }
        })
        .child((
            input()
                .node_ref(field)
                .attr("type", "search")
                .attr("name", "q")
                .attr("aria-label", "Search posts")
                .attr("placeholder", "Search posts")
                .attr("autocomplete", "off")
                .attr("value", query.get_untracked())
                .on(ev::input, move |event| search(&event_target_value(&event))),
            button()
                .attr("type", "submit")
                .attr("aria-label", "Search")
                .child(view! {
                    <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
                        <path
                            d="M14.5 8.5a6 6 0 1 1-12 0a6 6 0 0 1 12 0M13 13l5 5"
                            fill="none" stroke="currentColor" stroke-width="2.4"
                        />
                    </svg>
                }),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posts_are_under_writing_and_only_there() {
        let tabs = |path: &str| -> Vec<&str> {
            TABS.iter()
                .filter(|(href, _)| is_under(path, href))
                .map(|(_, label)| *label)
                .collect()
        };
        assert_eq!(tabs("/"), ["Catalog"]);
        assert_eq!(tabs("/archive"), ["Writing"]);
        assert_eq!(tabs("/post/first"), ["Writing"]);
        assert!(tabs("/colophon").is_empty());
    }
}
