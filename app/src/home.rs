//! Home page: the newest post on the board, then recent writing, notes and topics.

use leptos::{
    html::{a, aside, div, h1, h2, p, section},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};
use leptos_router::components::{A, AProps};

use crate::api::{select_activities, select_posts, select_tags};
use crate::components::{date, figure, load_failed, page_head, post_row};
use crate::notes;
use crate::types::Post;

/// Posts listed below the newest one.
const RECENT_POSTS: usize = 6;
/// Notes shown beside them.
const RECENT_NOTES: usize = 3;

/// Renders the home page.
pub fn component() -> impl IntoView {
    let posts = Resource::new_blocking(|| (), |()| select_posts(Vec::new()));
    let notes = Resource::new_blocking(
        || (),
        |()| async { select_activities(0).await.unwrap_or_default() },
    );
    let tags = Resource::new_blocking(
        || (),
        |()| async { select_tags().await.unwrap_or_default() },
    );

    let page = move || {
        let (mut notes, tags) = (notes.get()?, tags.get()?);
        let mut posts = match posts.get()? {
            Ok(posts) => posts.into_iter(),
            Err(_) => {
                return Some(
                    (
                        page_head::component("Alex Thola", INTRODUCTION),
                        div().class("wrap page").child(load_failed("The posts")),
                    )
                        .into_any(),
                );
            }
        };
        let newest = posts.next();
        let recent: Vec<Post> = posts.take(RECENT_POSTS).collect();
        // The posts themselves are already on this page.
        notes.retain(|note| !note.announces_post());
        notes.truncate(RECENT_NOTES);

        Some(
            (
                board(newest),
                div().class("wrap page home-columns").child((
                    section().child((
                        h2().child("Recent writing"),
                        div().class("stack").child(
                            recent
                                .into_iter()
                                .map(|post| post_row::component(post, true))
                                .collect::<Vec<_>>(),
                        ),
                        p().class("ui more").child(more("/archive", "All writing")),
                    )),
                    aside().child((
                        section().child((
                            h2().child("About"),
                            p().child(INTRODUCTION),
                            p().class("ui mt-3").child(more("/about", "More about me")),
                        )),
                        (!notes.is_empty()).then(|| {
                            section().child((
                                h2().child("Notes"),
                                div()
                                    .class("stack-tight")
                                    .child(notes.into_iter().map(notes::brief).collect::<Vec<_>>()),
                                p().class("ui mt-5").child(more("/notes", "All notes")),
                            ))
                        }),
                        (!tags.is_empty()).then(|| {
                            section().child((
                                h2().child("Topics"),
                                div().class("topics ui").child(
                                    tags.into_keys()
                                        .map(|tag| {
                                            a().href(format!("/archive?tag={tag}"))
                                                .class("link")
                                                .child(tag)
                                        })
                                        .collect::<Vec<_>>(),
                                ),
                            ))
                        }),
                    )),
                )),
            )
                .into_any(),
        )
    };

    (
        Title(
            TitleProps::builder()
                .text("Alex Thola | Tech Insights & Consulting")
                .build(),
        ),
        Suspense(
            SuspenseProps::builder()
                .fallback(page_head::loading)
                .children(TypedChildren::to_children(move || page))
                .build(),
        ),
    )
}

const INTRODUCTION: &str = "I'm a staff software engineer working on Rust, distributed systems \
    and observability. I write here about what holds up in practice.";

/// The newest post, large, with the E8 figure behind it.
fn board(newest: Option<Post>) -> impl IntoView {
    let text = match newest {
        Some(post) => {
            let title = post.title;
            (
                h1().child(A(AProps::builder()
                    .href(format!("/post/{}", post.slug.unwrap_or_default()))
                    .children(ToChildren::to_children(move || title))
                    .build())),
                p().class("lead").child(post.summary),
                p().class("ui soft meta")
                    .child(("Newest post, ", date::component(&post.created_at, true))),
            )
                .into_any()
        }
        None => (
            h1().child("Nothing published yet"),
            p().class("lead").child("The first post will appear here."),
        )
            .into_any(),
    };
    section().class("board page-head home-head").child(
        div()
            .class("wrap")
            .child((div().class("text").child(text), figure::home())),
    )
}

fn more(href: &'static str, label: &'static str) -> impl IntoView {
    a().href(href).class("link").child(label)
}
