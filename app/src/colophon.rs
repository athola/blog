//! Colophon: how the site is made.

use leptos::{
    html::{a, div, h2, li, p, ul},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::components::page_head;

/// Renders the /colophon route.
pub fn component() -> impl IntoView {
    (
        Title(TitleProps::builder().text("Colophon | Alex Thola").build()),
        page_head::component(
            "Colophon",
            "How this site is made: Rust on both ends, two families of type, no analytics.",
        ),
        div().class("prose").child((
            h2().child("The catalog"),
            p().child((
                "The site is laid out like a parts catalog, after ",
                a().href("https://www.mcmaster.com").child("McMaster-Carr"),
                ", whose printed one is a fat yellow book, and ",
                a().href("https://www.rockauto.com").child("RockAuto"),
                ", where everything is a few boxes away. Both put all they have in front of you and trust you to find it. The buttons owe their thickness to ",
                a().href("https://posthog.com").child("PostHog"),
                ".",
            )),
            h2().child("The name and the drawings"),
            p().child("Stand between two mirrors at an angle and you see yourself repeated in a ring. A Coxeter group is what you get from any set of such mirrors, in any number of dimensions, and a Coxeter element is one reflection in each of them, one after another."),
            p().child("The drawings are root systems: the arrows that stand at right angles to every mirror. Seen from the right direction, a Coxeter element turns the whole figure by one step. So the site computes a single wedge and rotates copies of it. The one on the front page is E8, with 240 points, 6,720 lines and 30 wedges, and its button applies the Coxeter element. Each post and project gets a smaller relative, chosen by its name, with one point marked."),
            h2().child("Type"),
            ul().child((
                item("Archivo", "https://github.com/Omnibus-Type/Archivo", "at its narrowest and nearly its heaviest, for headings"),
                item("Atkinson Hyperlegible Next", "https://www.brailleinstitute.org/freefont/", "for everything else, drawn so that no two letters look alike"),
                item("Atkinson Hyperlegible Mono", "https://www.brailleinstitute.org/freefont/", "for code"),
            )),
            h2().child("Software"),
            ul().child((
                item("Leptos", "https://leptos.dev", "renders pages on the server and in the browser"),
                item("Axum", "https://github.com/tokio-rs/axum", "serves them"),
                item("SurrealDB", "https://surrealdb.com", "stores posts, notes and projects"),
                item("Tailwind CSS", "https://tailwindcss.com", "builds the stylesheet"),
                item("cargo-leptos", "https://github.com/leptos-rs/cargo-leptos", "builds everything else"),
                item("DigitalOcean App Platform", "https://www.digitalocean.com/products/app-platform", "hosts the site, with the database behind Caddy"),
            )),
            h2().child("Source"),
            p().child((
                "The code is on ",
                a().href("https://github.com/athola/blog").child("GitHub"),
                " under the AGPL-3.0 license.",
            )),
        )),
    )
}

fn item(name: &'static str, href: &'static str, role: &'static str) -> impl IntoView {
    li().child((a().href(href).child(name), " ", role))
}
