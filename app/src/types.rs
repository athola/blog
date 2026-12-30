//! What pages, server functions and the database exchange.

use serde::{Deserialize, Serialize};
#[cfg(feature = "ssr")]
use surrealdb::types::{Datetime, Kind, RecordId, RecordIdKey, SurrealValue, Value};

/// What request handlers and server functions share.
#[cfg(feature = "ssr")]
#[derive(axum::extract::FromRef, Clone, Debug)]
pub struct AppState {
    pub db: crate::db::Database,
    pub leptos_options: leptos::config::LeptosOptions,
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

#[cfg(feature = "ssr")]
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

/// Who wrote a post. The database has more about them, which stays there.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ssr", derive(SurrealValue))]
pub struct Author {
    pub name: String,
}

/// A published post.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ssr", derive(SurrealValue))]
pub struct Post {
    pub title: String,
    pub summary: String,
    pub body: String,
    pub tags: Vec<String>,
    pub author: Author,
    /// In minutes. Zero if unknown.
    pub read_time: usize,
    pub slug: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub header_image: Option<String>,
}

/// What a list needs to know about a post: everything but its text and author.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ssr", derive(SurrealValue))]
pub struct PostCard {
    pub title: String,
    pub summary: String,
    pub slug: String,
    pub tags: Vec<String>,
    /// In minutes. Zero if unknown.
    pub read_time: usize,
    pub created_at: Timestamp,
}

/// A project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ssr", derive(SurrealValue))]
pub struct Reference {
    pub title: String,
    pub description: String,
    pub url: String,
    pub tech_stack: Vec<String>,
    /// One for each of `tech_stack`. The database checks that.
    pub teck_stack_percentage: Vec<u8>,
}

/// Where the site lives.
pub const SITE_URL: &str = "https://alexthola.com";

/// Another site that activity is synced from.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Origin {
    GitHub,
    X,
}

impl Origin {
    /// What readers know it as.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::X => "X",
        }
    }

    /// How the record keys of its activities start.
    #[must_use]
    pub const fn key_prefix(self) -> &'static str {
        match self {
            Self::GitHub => "github-",
            Self::X => "x-",
        }
    }
}

/// A note, the announcement of a post, or something synced from another site.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Activity {
    pub content: String,
    pub tags: Vec<String>,
    pub source: Option<String>,
    pub created_at: Timestamp,
    /// Unset for what was written here.
    pub origin: Option<Origin>,
}

/// A note to add, as sent to `/api/activities/create`.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NewActivity {
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source: Option<String>,
    /// The time it is added, if empty.
    #[serde(default)]
    pub created_at: Timestamp,
}

/// An activity as it is stored.
#[cfg(feature = "ssr")]
#[derive(Debug, Clone, PartialEq, SurrealValue)]
pub struct ActivityRow {
    pub id: RecordId,
    pub content: String,
    pub tags: Vec<String>,
    pub source: Option<String>,
    pub created_at: Timestamp,
}

#[cfg(feature = "ssr")]
impl From<ActivityRow> for Activity {
    fn from(row: ActivityRow) -> Self {
        let origin = match &row.id.key {
            RecordIdKey::String(key) => [Origin::GitHub, Origin::X]
                .into_iter()
                .find(|origin| key.starts_with(origin.key_prefix())),
            _ => None,
        };
        Self {
            content: row.content,
            tags: row.tags,
            source: row.source,
            created_at: row.created_at,
            origin,
        }
    }
}

impl Activity {
    /// Whether this note links to a post on this site, as announcements do.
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

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_new_activity_needs_only_its_text() {
        let activity: NewActivity = serde_json::from_value(json!({ "content": "Hi" })).unwrap();
        assert_eq!(
            activity,
            NewActivity {
                content: "Hi".to_string(),
                ..Default::default()
            }
        );
        let invalid = json!({ "content": 123, "tags": "not-an-array" });
        assert!(serde_json::from_value::<NewActivity>(invalid).is_err());
    }

    #[test]
    fn only_synced_activities_have_an_origin() {
        let origin = |key: &str| {
            Activity::from(ActivityRow {
                id: RecordId::new("activity", key),
                content: String::new(),
                tags: vec![],
                source: None,
                created_at: Timestamp::default(),
            })
            .origin
        };
        assert_eq!(origin("github-1"), Some(Origin::GitHub));
        assert_eq!(origin("x-1"), Some(Origin::X));
        assert_eq!(origin("post-github-1"), None);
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
