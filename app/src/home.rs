//! Home page: everything on the site, by department.

use leptos::{
    html::{
        a, article, aside, details, div, h1, h2, li, p, section, small, span, strong, summary, ul,
    },
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::catalog::by_topic;
use crate::components::{figure, load_failed, page_head, post_row, topic_href, when_loaded};
use crate::types::{PostCard, Reference};
use crate::{lists, notes};

/// Posts under "New". With no more than these, topics would only repeat them.
const NEW_POSTS: usize = 4;
/// The latest notes shown.
const NEW_NOTES: usize = 3;

const INTRODUCTION: &str = "I'm Alex Thola, a staff software engineer. I write here about what \
    holds up in practice.";

/// Renders the home page.
pub fn component() -> impl IntoView {
    let (posts, projects, notes) = (lists::posts(), lists::projects(), lists::notes());

    let page = move || {
        let (posts, projects, notes) = (posts.get()?, projects.get()?, notes.get()?);
        let projects_failed = projects.is_err();
        let notes_failed = notes.is_err();
        let (projects, mut notes) = (projects.unwrap_or_default(), notes.unwrap_or_default());
        // The posts themselves are already on this page.
        notes.retain(|note| !note.announces_post());
        notes.truncate(NEW_NOTES);

        let loaded = posts.is_ok();
        let posts = posts.unwrap_or_default();
        let new: Vec<PostCard> = posts.iter().take(NEW_POSTS).cloned().collect();
        let topics = by_topic(&posts);
        let departments = (posts.len() > NEW_POSTS).then(|| topics.clone());
        let has_index = !topics.is_empty() || !projects.is_empty();

        let sections = div().child((
            opening(),
            department(
                "New",
                Some("/archive"),
                if !loaded {
                    load_failed("The posts")
                } else if new.is_empty() {
                    p().child((
                        "No posts yet. The ",
                        a().href("/feed/rss.xml")
                            .attr("rel", "external")
                            .child("RSS feed"),
                        " will have the first one.",
                    ))
                    .into_any()
                } else {
                    div()
                        .class("news")
                        .child(new.into_iter().map(post_row::new).collect::<Vec<_>>())
                        .into_any()
                },
            ),
            departments.map(|topics| {
                topics
                    .into_iter()
                    .map(|(topic, posts)| {
                        let tiles = posts.into_iter().map(post_row::tile).collect::<Vec<_>>();
                        let href = topic_href(&topic);
                        department(topic, Some(href), div().class("tiles").child(tiles))
                    })
                    .collect::<Vec<_>>()
            }),
            projects_failed.then(|| {
                let notice = load_failed("The projects");
                department("Projects", Some("/references"), notice)
            }),
            (!projects.is_empty()).then(|| {
                let tiles = projects.iter().map(project_tile).collect::<Vec<_>>();
                department(
                    "Projects",
                    Some("/references"),
                    div().class("tiles").child(tiles),
                )
            }),
            notes_failed.then(|| department("Notes", Some("/notes"), load_failed("The notes"))),
            (!notes.is_empty()).then(|| {
                let rows = notes.into_iter().map(notes::row).collect::<Vec<_>>();
                department("Notes", Some("/notes"), div().class("stack").child(rows))
            }),
            department(
                "Figures",
                None::<&str>,
                (
                    p().class("department-note").child((
                        "Every post gets one of these. Press one to turn it, or ",
                        a().href("/colophon").child("read what they are"),
                        ".",
                    )),
                    div()
                        .class("tiles")
                        .child(Vec::from(figure::ALL.map(figure::tile))),
                ),
            ),
        ));
        Some(if has_index {
            div()
                .class("columns home")
                .child((sections, index(topics, projects)))
                .into_any()
        } else {
            sections.into_any()
        })
    };

    (
        Title(
            TitleProps::builder()
                .text("Alex Thola | Tech Insights & Consulting")
                .build(),
        ),
        page_head::description(INTRODUCTION),
        when_loaded(page),
    )
}

fn opening() -> impl IntoView {
    section().class("opening").child((
        div().child((
            h1().child(
                "Notes on Rust, distributed systems and observability, filed where you can find them",
            ),
            p().class("lead").child(INTRODUCTION),
        )),
        figure::turntable(),
    ))
}

/// A titled section. The title leads to the page with everything in it.
fn department(
    title: impl Into<String>,
    href: Option<impl Into<String>>,
    content: impl IntoView,
) -> impl IntoView {
    let title = title.into();
    let title = match href {
        Some(href) => a().href(href.into()).child(title).into_any(),
        None => title.into_any(),
    };
    section()
        .class("department")
        .child((h2().child(title), content))
}

/// Topics and projects as a tree. Works without JavaScript.
fn index(
    topics: std::collections::BTreeMap<String, Vec<PostCard>>,
    projects: Vec<Reference>,
) -> impl IntoView {
    let branch = |name: String, open: bool, links: Vec<(String, String)>| {
        let count = links.len();
        let links = links
            .into_iter()
            .map(|(href, title)| li().child(a().href(href).child(title)))
            .collect::<Vec<_>>();
        details().attr("open", open).child((
            summary().child((name, " ", span().class("soft").child(count))),
            ul().child(links),
        ))
    };
    let mut branches: Vec<_> = topics
        .into_iter()
        .enumerate()
        .map(|(i, (topic, posts))| {
            let links = posts
                .into_iter()
                .map(|post| (format!("/post/{}", post.slug), post.title))
                .collect();
            // One is open to show what the boxes do.
            branch(topic, i == 0, links)
        })
        .collect();
    if !projects.is_empty() {
        let links = projects
            .into_iter()
            .map(|project| (project.url, project.title))
            .collect();
        branches.push(branch("projects".to_string(), false, links));
    }
    aside()
        .class("rail tree")
        .attr("aria-labelledby", "index")
        .child((h2().attr("id", "index").child("Index"), branches))
}

fn project_tile(project: &Reference) -> impl IntoView + use<> {
    article().child(
        a().href(project.url.clone())
            .attr("rel", "noopener noreferrer")
            .class("tile")
            .child((
                figure::plate(&project.title),
                strong().child(project.title.clone()),
                small().child(project.tech_stack.join(", ")),
            )),
    )
}
