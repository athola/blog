//! This module defines the core data structures (structs and enums) used throughout
//! the blog application.
//!
//! It includes definitions for `AppState` (for server-side state management),
//! `Author`, `Post`, `Reference`, and `Activity` records, along with their
//! serialization/deserialization logic and `Default` implementations.

use serde::{Deserialize, Serialize};
use surrealdb::types::{Datetime, Kind, RecordId, RecordIdKey, SurrealValue, Value};

#[cfg(feature = "ssr")]
use axum::extract::FromRef;
#[cfg(feature = "ssr")]
use leptos::config::LeptosOptions;
#[cfg(feature = "ssr")]
use surrealdb::Surreal;

#[cfg(feature = "ssr")]
#[derive(FromRef, Debug, Clone)]
pub struct AppState {
    pub db: std::sync::Arc<Surreal<crate::db::Client>>,
    pub leptos_options: std::sync::Arc<LeptosOptions>,
}

#[cfg(feature = "ssr")]
impl FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos_options.as_ref().clone()
    }
}

/// A point in time: a `datetime` in the database, text everywhere else.
///
/// SurrealDB does not convert between `datetime` and `String`, so a plain
/// `String` field fails to load. Empty means unset, which lets the column's
/// `DEFAULT` apply on create.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct Timestamp(pub String);

impl Timestamp {
    /// The `YYYY-MM-DD` part.
    #[must_use]
    pub fn date(&self) -> &str {
        self.0.split('T').next().unwrap_or_default()
    }
}

impl std::ops::Deref for Timestamp {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl From<String> for Timestamp {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl SurrealValue for Timestamp {
    fn kind_of() -> Kind {
        Datetime::kind_of()
    }

    fn into_value(self) -> Value {
        if self.0.is_empty() {
            return Value::None;
        }
        // Text that is not a date is passed on for the database to reject.
        self.0
            .parse::<Datetime>()
            .map_or_else(|_| Value::String(self.0), Value::Datetime)
    }

    fn from_value(value: Value) -> Result<Self, surrealdb::Error> {
        Datetime::from_value(value).map(|datetime| Self(datetime.to_string()))
    }
}

/// Represents an author of a blog post.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, SurrealValue)]
pub struct Author {
    pub id: RecordId,
    pub name: String,
    pub email: String,
    pub bio: Option<String>,
    pub linkedin: Option<String>,
    pub twitter: Option<String>,
    pub github: Option<String>,
}

impl Default for Author {
    fn default() -> Self {
        Self {
            id: RecordId::new("author", "0"),
            name: String::new(),
            email: String::new(),
            bio: None,
            linkedin: None,
            twitter: None,
            github: None,
        }
    }
}

/// Represents a blog post.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, SurrealValue)]
pub struct Post {
    pub id: RecordId,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub tags: Vec<String>,
    pub author: Author,
    pub read_time: usize,
    pub total_views: usize,
    pub slug: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub is_published: bool,
    pub header_image: Option<String>,
}

impl Default for Post {
    fn default() -> Self {
        Self {
            id: RecordId::new("post", "0"),
            title: String::new(),
            summary: String::new(),
            body: String::new(),
            tags: vec![],
            author: Author::default(),
            read_time: 0,
            total_views: 0,
            slug: None,
            created_at: Timestamp::default(),
            updated_at: Timestamp::default(),
            is_published: true,
            header_image: None,
        }
    }
}

/// What a list needs to know about a post: everything but its text and author.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq, SurrealValue)]
pub struct PostCard {
    pub title: String,
    pub summary: String,
    pub slug: String,
    pub tags: Vec<String>,
    pub read_time: usize,
    pub created_at: Timestamp,
}

/// Represents a project reference or portfolio item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, SurrealValue)]
pub struct Reference {
    pub id: RecordId,
    pub title: String,
    pub description: String,
    pub url: String,
    pub tags: Vec<String>,
    pub tech_stack: Vec<String>,
    pub teck_stack_percentage: Vec<u8>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub is_published: bool,
}

fn unset(timestamp: &Timestamp) -> bool {
    timestamp.is_empty()
}

/// Represents an activity record, typically for an activity stream or event log.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq, SurrealValue)]
pub struct Activity {
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<RecordId>,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "unset")]
    pub created_at: Timestamp,
}

/// Where the site lives.
pub const SITE_URL: &str = "https://alexthola.com";

/// Start of the record key of activities synced from GitHub.
pub const GITHUB_ID_PREFIX: &str = "github-";
/// Start of the record key of activities synced from X.
pub const X_ID_PREFIX: &str = "x-";

impl Activity {
    /// Where a synced activity came from. `None` for notes written here.
    #[must_use]
    pub fn origin(&self) -> Option<&'static str> {
        let RecordIdKey::String(key) = &self.id.as_ref()?.key else {
            return None;
        };
        if key.starts_with(GITHUB_ID_PREFIX) {
            Some("GitHub")
        } else if key.starts_with(X_ID_PREFIX) {
            Some("X")
        } else {
            None
        }
    }

    /// Whether the database wrote this note because a post was published.
    #[must_use]
    pub fn announces_post(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| source.starts_with(&format!("{SITE_URL}/post/")))
    }

    /// The text, without the address that announcements repeat at the end.
    #[must_use]
    pub fn text(&self) -> &str {
        self.source
            .as_ref()
            .and_then(|source| self.content.strip_suffix(&format!(" ({source})")))
            .unwrap_or(&self.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn activity_fills_defaults_and_omits_unset_fields() {
        let activity: Activity = serde_json::from_value(json!({ "content": "Hi" })).unwrap();
        assert_eq!(
            activity,
            Activity {
                content: "Hi".to_string(),
                ..Default::default()
            }
        );
        // SurrealDB assigns `id` and `created_at`, so neither may be sent empty.
        assert_eq!(
            serde_json::to_value(&activity).unwrap(),
            json!({ "content": "Hi", "tags": [], "source": null })
        );
    }

    #[test]
    fn activity_rejects_wrong_field_types() {
        let invalid = json!({ "content": 123, "tags": "not-an-array" });
        assert!(serde_json::from_value::<Activity>(invalid).is_err());
    }

    #[test]
    fn only_synced_activities_have_an_origin() {
        let with_id = |key: &str| Activity {
            id: Some(RecordId::new("activity", key)),
            ..Default::default()
        };
        assert_eq!(with_id("github-1").origin(), Some("GitHub"));
        assert_eq!(with_id("x-1").origin(), Some("X"));
        assert_eq!(with_id("post-github-1").origin(), None);
        assert_eq!(Activity::default().origin(), None);
    }

    #[test]
    fn post_announcements_are_recognized_and_lose_their_address() {
        let note = |content: &str, source: &str| Activity {
            content: content.to_string(),
            source: Some(source.to_string()),
            ..Default::default()
        };
        let url = "https://alexthola.com/post/hi";
        let announcement = note(&format!("Published: Hi ({url})"), url);
        assert!(announcement.announces_post());
        assert_eq!(announcement.text(), "Published: Hi");

        let other = note("Worth reading (again)", "https://example.com");
        assert!(!other.announces_post());
        assert_eq!(other.text(), "Worth reading (again)");
    }

    #[test]
    fn timestamp_is_a_datetime_in_the_database_and_text_in_json() {
        let text = "2026-04-30T12:00:00Z";
        let timestamp = Timestamp(text.to_string());

        let stored = timestamp.clone().into_value();
        assert_eq!(stored, Value::Datetime(text.parse().unwrap()));
        assert_eq!(Timestamp::from_value(stored).unwrap(), timestamp);
        assert_eq!(serde_json::to_value(&timestamp).unwrap(), json!(text));
        assert_eq!(Timestamp::default().into_value(), Value::None);
        assert_eq!(timestamp.date(), "2026-04-30");
        assert_eq!(Timestamp::default().date(), "");
    }
}
