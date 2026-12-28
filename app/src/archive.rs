//! Every post, grouped by year. `?tag=` narrows the list to one topic.
//!
//! The whole list is rendered at once. See PLAN.md for pagination.

use leptos::{
    html::{a, div, h2, nav, section},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};
use leptos_router::hooks::use_query_map;

use crate::api::{select_posts, select_tags};
use crate::components::{load_failed, page_head, post_row};
use crate::types::Post;

/// Renders the /archive route.
pub fn component() -> impl IntoView {
    let query = use_query_map();
    let tag = Memo::new(move |_| query.with(|query| query.get("tag").unwrap_or_default()));

    let posts = Resource::new_blocking(
        move || tag.get(),
        |tag| async move {
            let filter = if tag.is_empty() { vec![] } else { vec![tag] };
            select_posts(filter).await
        },
    );
    let tags = Resource::new_blocking(
        || (),
        |()| async { select_tags().await.unwrap_or_default() },
    );

    let page = move || {
        let tag = tag.get();
        let (tags, posts) = (tags.get()?, posts.get()?);
        let lead = match &posts {
            Ok(posts) => describe(posts.len(), &tag),
            Err(_) => String::new(),
        };
        let list = match posts {
            Err(_) => load_failed("The posts"),
            Ok(posts) => group_by_year(posts)
                .into_iter()
                .map(|(year, posts)| year_group(year, posts))
                .collect::<Vec<_>>()
                .into_any(),
        };
        Some((
            page_head::component("Writing", lead),
            div().class("wrap page").child((
                nav()
                    .class("topics ui mb-16")
                    .attr("aria-label", "Topics")
                    .child((
                        topic(
                            "Everything".to_string(),
                            "/archive".to_string(),
                            tag.is_empty(),
                        ),
                        tags.into_iter()
                            .map(|(name, count)| {
                                topic(
                                    format!("{name} ({count})"),
                                    format!("/archive?tag={name}"),
                                    name == tag,
                                )
                            })
                            .collect::<Vec<_>>(),
                    )),
                list,
            )),
        ))
    };

    (
        Title(
            TitleProps::builder()
                .text(move || match tag.get().as_str() {
                    "" => "Writing | Alex Thola".to_string(),
                    tag => format!("Writing about {tag} | Alex Thola"),
                })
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

fn topic(label: String, href: String, current: bool) -> impl IntoView {
    a().href(href)
        .class("link")
        .attr("aria-current", current.then_some("true"))
        .child(label)
}

/// "12 posts", "1 post about rust", "Nothing about cobol yet".
fn describe(count: usize, tag: &str) -> String {
    let about = if tag.is_empty() {
        String::new()
    } else {
        format!(" about {tag}")
    };
    match count {
        0 => format!("Nothing{about} yet"),
        1 => format!("1 post{about}"),
        _ => format!("{count} posts{about}"),
    }
}

fn year_group(year: String, posts: Vec<Post>) -> impl IntoView {
    let dated = year != UNDATED;
    section().class("year").attr("id", year.clone()).child((
        h2().child(year),
        div().class("stack").child(
            posts
                .into_iter()
                .map(|post| post_row::component(post, !dated))
                .collect::<Vec<_>>(),
        ),
    ))
}

const UNDATED: &str = "Undated";

/// Groups posts by the year they were created, keeping their order.
fn group_by_year(posts: Vec<Post>) -> Vec<(String, Vec<Post>)> {
    let mut groups: Vec<(String, Vec<Post>)> = Vec::new();
    for post in posts {
        let year = match post.created_at.split('-').next() {
            Some(year) if year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) => year,
            _ => UNDATED,
        }
        .to_string();
        match groups.iter_mut().find(|(y, _)| y == &year) {
            Some((_, list)) => list.push(post),
            None => groups.push((year, vec![post])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_by_year_keeps_order_and_collects_undated_posts() {
        let posts = ["2026-04-01", "2026-01-01", "2025-12-31", "garbage"].map(|date| Post {
            created_at: date.to_string().into(),
            ..Post::default()
        });
        let groups: Vec<(String, usize)> = group_by_year(posts.to_vec())
            .into_iter()
            .map(|(year, posts)| (year, posts.len()))
            .collect();
        let expected = [("2026", 2), ("2025", 1), (UNDATED, 1)];
        assert_eq!(
            groups,
            expected.map(|(year, count)| (year.to_string(), count))
        );
        assert!(group_by_year(vec![]).is_empty());
    }

    #[test]
    fn describe_counts_posts() {
        assert_eq!(describe(12, ""), "12 posts");
        assert_eq!(describe(1, "rust"), "1 post about rust");
        assert_eq!(describe(0, "cobol"), "Nothing about cobol yet");
    }
}
