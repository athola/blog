//! Every post, grouped by year. `?tag=` narrows the list to one topic, and `?q=`
//! to the posts that contain some words.
//!
//! The whole list is loaded once, so narrowing it is immediate. See PLAN.md for
//! pagination.

use leptos::{
    html::{a, aside, div, h1, h2, li, p, section, ul},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};
use leptos_router::hooks::use_query_map;

use crate::api::select_post_cards;
use crate::catalog::{by_topic, matches};
use crate::components::{load_failed, page_head, post_row, topic_href, when_loaded};
use crate::types::PostCard;

/// Renders the /archive route.
pub fn component() -> impl IntoView {
    let query = use_query_map();
    let parameter = move |name: &'static str| {
        Memo::new(move |_| query.with(|query| query.get(name).unwrap_or_default()))
    };
    let (tag, words) = (parameter("tag"), parameter("q"));
    let posts = Resource::new_blocking(|| (), |()| select_post_cards());

    let page = move || {
        let posts = match posts.get()? {
            Ok(posts) => posts,
            Err(_) => return Some(load_failed("The posts")),
        };
        let topics = by_topic(&posts);
        let total = posts.len();
        let shown = Memo::new(move |_| {
            let (tag, words) = (tag.get(), words.get());
            posts
                .iter()
                .filter(|post| tag.is_empty() || post.tags.contains(&tag))
                .filter(|post| matches(post, &words))
                .cloned()
                .collect::<Vec<_>>()
        });
        let results = div().child((
            p().class("count")
                .attr("role", "status")
                .child(move || shown.with(|posts| describe(posts.len(), &tag.get(), &words.get()))),
            move || {
                group_by_year(shown.get())
                    .into_iter()
                    .map(|(year, posts)| year_group(year, posts))
                    .collect::<Vec<_>>()
            },
        ));
        if topics.is_empty() {
            return Some(results.into_any());
        }
        let links = std::iter::once((String::new(), total))
            .chain(
                topics
                    .into_iter()
                    .map(|(topic, posts)| (topic, posts.len())),
            )
            .map(|(topic, count)| topic_link(topic, count, tag))
            .collect::<Vec<_>>();
        Some(
            div()
                .class("columns")
                .child((
                    aside()
                        .class("rail topics")
                        .attr("aria-labelledby", "topics")
                        .child((h2().attr("id", "topics").child("Topics"), ul().child(links))),
                    results,
                ))
                .into_any(),
        )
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
        page_head::description("Every post by Alex Thola, by year and topic."),
        div().class("page-head").child(h1().child("Writing")),
        when_loaded(page),
    )
}

/// The link for one topic, or for everything if `topic` is empty.
fn topic_link(topic: String, count: usize, current: Memo<String>) -> impl IntoView {
    let (href, label) = if topic.is_empty() {
        ("/archive".to_string(), "everything".to_string())
    } else {
        (topic_href(&topic), topic.clone())
    };
    li().child(
        a().href(href)
            .attr("aria-current", move || {
                current.with(|current| *current == topic).then_some("true")
            })
            .child(format!("{label} ({count})")),
    )
}

/// "12 posts", "1 post about rust", "No posts with “cobol”".
fn describe(count: usize, tag: &str, words: &str) -> String {
    let mut text = match count {
        0 => "No posts".to_string(),
        1 => "1 post".to_string(),
        _ => format!("{count} posts"),
    };
    if !tag.is_empty() {
        text.push_str(&format!(" about {tag}"));
    }
    if !words.trim().is_empty() {
        text.push_str(&format!(" with “{}”", words.trim()));
    } else if count == 0 {
        text.push_str(" yet");
    }
    text
}

fn year_group(year: String, posts: Vec<PostCard>) -> impl IntoView {
    let dated = year != UNDATED;
    section().class("department").child((
        h2().child(year),
        posts
            .into_iter()
            .map(|post| post_row::component(post, !dated))
            .collect::<Vec<_>>(),
    ))
}

const UNDATED: &str = "Undated";

/// Groups posts by the year they were created, keeping their order.
fn group_by_year(posts: Vec<PostCard>) -> Vec<(String, Vec<PostCard>)> {
    let mut groups: Vec<(String, Vec<PostCard>)> = Vec::new();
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
        let posts = ["2026-04-01", "2026-01-01", "2025-12-31", "garbage"].map(|date| PostCard {
            created_at: date.to_string().into(),
            ..PostCard::default()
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
        for (count, tag, words, expected) in [
            (12, "", "", "12 posts"),
            (1, "rust", "", "1 post about rust"),
            (0, "cobol", " ", "No posts about cobol yet"),
            (2, "", " pin ", "2 posts with “pin”"),
            (0, "", "cobol", "No posts with “cobol”"),
        ] {
            assert_eq!(describe(count, tag, words), expected);
        }
    }
}
