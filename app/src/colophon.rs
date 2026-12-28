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
            "How this site is made: Rust on both ends, three typefaces, no analytics.",
        ),
        div().class("wrap page").child(div().class("prose max-w-[42rem]").child((
            h2().child("The name and the drawings"),
            p().child("Stand between two mirrors at an angle and you see yourself repeated in a ring. A Coxeter group is what you get from any set of such mirrors, in any number of dimensions, and a Coxeter element is one reflection in each of them, one after another."),
            p().child("The drawings are root systems: the arrows that stand at right angles to every mirror. Seen from the right direction, a Coxeter element turns the whole figure by one step. So the site computes a single wedge and rotates copies of it. The one on the front page is E8, with 240 points, 6,720 lines and 30 wedges. Each post gets a smaller relative, chosen by its address."),
            h2().child("Type"),
            ul().child((
                item("Familjen Grotesk", "https://github.com/Familjen/Familjen-Grotesk", "for headings and navigation"),
                item("STIX Two Text", "https://www.stixfonts.org", "for reading, drawn to sit beside mathematics"),
                item("Spline Sans Mono", "https://github.com/SorkinType/SplineSansMono", "for code"),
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
        ))),
    )
}

fn item(name: &'static str, href: &'static str, role: &'static str) -> impl IntoView {
    li().child((a().href(href).child(name), " ", role))
}
