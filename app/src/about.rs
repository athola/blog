//! About: who writes this, and where else to find them.

use leptos::{
    html::{a, div, img, p, script},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::components::page_head;

const AVATAR_URL: &str = "https://avatars.githubusercontent.com/u/9769290?s=400&u=84fd5ddd993912372430ed97b768bf202827989b&v=4";

const PERSON_JSONLD: &str = r#"{"@context":"https://schema.org","@type":"Person","name":"Alex Thola","url":"https://alexthola.com/about","image":"https://avatars.githubusercontent.com/u/9769290?s=400&u=84fd5ddd993912372430ed97b768bf202827989b&v=4","jobTitle":"Staff Software Engineer","sameAs":["https://github.com/athola","https://www.linkedin.com/in/alexthola","https://x.com/alexthola"]}"#;

/// Renders the /about route.
pub fn component() -> impl IntoView {
    (
        Title(TitleProps::builder().text("About | Alex Thola").build()),
        script()
            .attr("type", "application/ld+json")
            .inner_html(PERSON_JSONLD),
        page_head::component(
            "Alex Thola",
            "Staff software engineer and Rust consultant. I design systems for performance and \
             reliability, and write about it here.",
        ),
        div().class("wrap page about-columns").child((
            img()
                .src(AVATAR_URL)
                .alt("Portrait of Alex Thola")
                .attr("width", "176")
                .attr("height", "176")
                .class("portrait"),
            div().class("prose").child((
                p().child("My work is mostly Rust, distributed systems, and observability. I like solving network and operating system problems with fast, simple programs, and I consult on Rust architecture, runtime tuning, and engineering productivity for teams shipping systems software."),
                p().child("This blog is a long-running notebook of what I've learned, what I'm working on, and what I think holds up after a few years of practice. Posts lean toward Rust internals, async runtimes, and the habits that make small teams effective."),
                p().child((
                    "To work together, ",
                    a().href("/contact").child("send me a message"),
                    ". I'm also on ",
                    a().href("https://github.com/athola").child("GitHub"),
                    ", ",
                    a().href("https://www.linkedin.com/in/alexthola").child("LinkedIn"),
                    " and ",
                    a().href("https://x.com/alexthola").child("X"),
                    ".",
                )),
                p().child((
                    "New posts are in the ",
                    a().href("/feed/rss.xml").rel("external").child("RSS"),
                    " and ",
                    a().href("/feed/feed.xml").rel("external").child("Atom"),
                    " feeds. The ",
                    a().href("/colophon").child("colophon"),
                    " explains how the site is made, and what the drawings are.",
                )),
            )),
        )),
    )
}
