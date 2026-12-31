//! Ways to look things up in the list of posts.

use crate::types::PostCard;
use std::collections::BTreeMap;

/// Every topic with its posts, in the order given. A post with two topics is
/// listed under both.
pub fn by_topic(posts: &[PostCard]) -> BTreeMap<String, Vec<PostCard>> {
    let mut topics = BTreeMap::<String, Vec<PostCard>>::new();
    for post in posts {
        for tag in &post.tags {
            topics.entry(tag.clone()).or_default().push(post.clone());
        }
    }
    topics
}

/// Whether every word of `query` appears in the post's title, summary or topics.
pub fn matches(post: &PostCard, query: &str) -> bool {
    let text = format!("{} {} {}", post.title, post.summary, post.tags.join(" ")).to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(title: &str, tags: &[&str]) -> PostCard {
        PostCard {
            title: title.to_string(),
            summary: "About waiting".to_string(),
            tags: tags.iter().map(ToString::to_string).collect(),
            ..PostCard::default()
        }
    }

    #[test]
    fn a_post_is_listed_under_each_of_its_topics() {
        let topics = by_topic(&[
            post("One", &["rust", "async"]),
            post("Two", &["rust"]),
            post("Three", &[]),
        ]);
        let titles =
            |topic: &str| -> Vec<&str> { topics[topic].iter().map(|post| &*post.title).collect() };
        assert_eq!(topics.len(), 2);
        assert_eq!(titles("rust"), ["One", "Two"]);
        assert_eq!(titles("async"), ["One"]);
    }

    #[test]
    fn search_needs_every_word_somewhere() {
        let post = post("Pinning in Rust", &["async"]);
        for query in ["", "  ", "PIN", "rust async", "waiting pinning"] {
            assert!(matches(&post, query), "{query:?}");
        }
        for query in ["go", "rust go"] {
            assert!(!matches(&post, query), "{query:?}");
        }
    }
}
