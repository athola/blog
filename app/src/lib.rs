//! The site's pages: the HTML document around them, the routes, and the server
//! functions they load their data with.

use crate::components::{footer, header, not_found};
#[cfg(feature = "ssr")]
use leptos::html::{body, head, html, link, meta, script};
use leptos::prelude::*;
use leptos_meta::provide_meta_context;
#[cfg(feature = "ssr")]
use leptos_meta::{HashedStylesheet, HashedStylesheetProps, MetaTags, Title, TitleProps};
use leptos_router::{
    ParamSegment, SsrMode, StaticSegment,
    components::{FlatRoutes, Route, Router},
    hooks::use_location,
};

mod about; // About / bio / colophon link
pub mod api; // API endpoints and types
mod archive; // Year-grouped chronological archive of posts
mod catalog; // Looking up posts by topic and by words
mod colophon; // Colophon: site tech stack, fonts, license
mod components; // Reusable UI components
mod contact; // Contact page logic and components
#[cfg(feature = "ssr")]
pub mod db; // Database connection type and query helper
mod home; // Homepage logic and components
mod lists; // Lists that several pages show, kept for one visit
mod notes; // Notes (microblog) page that replaces /activity
mod post; // Post display logic and components
mod references; // References page logic and components
pub mod types; // Shared type definitions

/// Sets the status of the response, if one is being written.
#[cfg(feature = "ssr")]
pub(crate) fn set_status(status: axum::http::StatusCode) {
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(status);
    }
}

/// The HTML document that every page is in.
#[cfg(feature = "ssr")]
pub fn shell(options: LeptosOptions) -> impl IntoView {
    provide_meta_context();

    // Applies a theme the reader chose, before the first paint. Everyone else
    // gets the system's, which the stylesheet handles by itself.
    let theme_prepaint = "try{var t=localStorage.getItem('alexthola-theme');\
        if(t)document.documentElement.dataset.theme=t}catch(e){}";

    let html_comp = html().lang("en").child((
        head().child((
            meta().charset("utf-8"),
            meta()
                .name("viewport")
                .content("width=device-width, initial-scale=1"),
            meta()
                .name("theme-color")
                .content("#ffc91f")
                .attr("media", "(prefers-color-scheme: light)"),
            meta()
                .name("theme-color")
                .content("#1d2f8f")
                .attr("media", "(prefers-color-scheme: dark)"),
            link()
                .rel("icon")
                .r#type("image/svg+xml")
                .href("/public/favicon.svg"),
            preload_font("archivo-condensed"),
            preload_font("atkinson-hyperlegible-next"),
            script().inner_html(theme_prepaint),
            HydrationScripts(
                HydrationScriptsProps::builder()
                    .options(options.clone())
                    .build(),
            ),
            // Plain links, not `leptos_meta::Stylesheet`, and before `MetaTags`.
            // In the browser, a page with its own `Link`s takes over whatever
            // `leptos_meta` wrote, and removes it when the reader leaves.
            HashedStylesheet(
                HashedStylesheetProps::builder()
                    .options(options)
                    .id("leptos")
                    .build(),
            ),
            link()
                .id("katex")
                .rel("stylesheet")
                .href("/public/katex.min.css"),
            MetaTags(),
            // Feed advertisements: Atom and RSS.
            // Markdown alternate per-post is added in app/src/post.rs.
            link()
                .rel("alternate")
                .r#type("application/atom+xml")
                .href("/feed/feed.xml")
                .attr("title", "alexthola.com | Atom"),
            link()
                .rel("alternate")
                .r#type("application/rss+xml")
                .href("/feed/rss.xml")
                .attr("title", "alexthola.com | RSS"),
            Title(
                TitleProps::builder()
                    .text("Alex Thola's Blog | Tech Insights & Consulting")
                    .formatter(escape_title)
                    .build(),
            ),
        )),
        body().child(self::component),
    ));

    view! {
        <!DOCTYPE html>
        {html_comp}
    }
}

/// Escapes a page title for the HTML document. `leptos_meta` writes titles as
/// they are, and some contain text from the address. In the browser titles are
/// set as plain text, so this is only for the server.
#[cfg(feature = "ssr")]
fn escape_title(title: String) -> String {
    title.replace('&', "&amp;").replace('<', "&lt;")
}

/// Fetches a font every page needs before the stylesheet asks for it.
#[cfg(feature = "ssr")]
fn preload_font(name: &str) -> impl IntoView + use<> {
    link()
        .rel("preload")
        .href(format!("/fonts/{name}.woff2"))
        .attr("as", "font")
        .attr("type", "font/woff2")
        .attr("crossorigin", "anonymous")
}

/// The root component of the application, responsible for defining the main layout and routing.
///
/// This component sets up the router, global layout (header, main content area, footer),
/// and defines the application's routes. It also includes a fallback for 404 (Not Found) errors.
#[must_use]
pub fn component() -> impl IntoView {
    provide_meta_context();

    view! {
        <Router>
            // External, so that the browser follows it and moves the keyboard's place.
            <a href="#main-content" rel="external" class="skip-link">"Skip to content"</a>
            {header::component()}
            <main id="main-content" class="sheet" tabindex="-1" node_ref=main_element()>
                // Pages that load data are sent whole, so that they can be read
                // without JavaScript and can answer with an error status.
                <FlatRoutes fallback=not_found::component>
                    <Route path=StaticSegment("") view=home::component ssr=SsrMode::Async/>
                    <Route path=StaticSegment("archive") view=archive::component ssr=SsrMode::Async/>
                    <Route path=StaticSegment("references") view=references::component ssr=SsrMode::Async/>
                    <Route path=StaticSegment("about") view=about::component/>
                    <Route path=StaticSegment("colophon") view=colophon::component/>
                    <Route path=StaticSegment("contact") view=contact::component/>
                    <Route path=(StaticSegment("post"), ParamSegment("slug")) view=post::component ssr=SsrMode::Async/>
                    // /activity redirects here. See server/src/router.rs.
                    <Route path=StaticSegment("notes") view=notes::component ssr=SsrMode::Async/>
                </FlatRoutes>
            </main>
            {footer::component()}
        </Router>
    }
}

/// The element that holds the page. It takes the focus after a move to another
/// page, or the keyboard would be left where the old page was.
fn main_element() -> NodeRef<leptos::html::Main> {
    let main: NodeRef<leptos::html::Main> = NodeRef::new();
    let path = use_location().pathname;
    Effect::new(move |previous: Option<String>| {
        let path = path.get();
        // Typing in the search field changes the page without leaving the field.
        let searching = || {
            document()
                .active_element()
                .and_then(|active| active.closest(".search").ok().flatten())
                .is_some()
        };
        if previous.is_some_and(|previous| previous != path)
            && !searching()
            && let Some(main) = main.get_untracked()
        {
            let _ = main.focus();
        }
        path
    });
    main
}
