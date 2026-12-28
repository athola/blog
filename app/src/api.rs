//! This module provides server functions for the blog application's API,
//! facilitating interactions with the SurrealDB database.
//!
//! It includes functions for fetching posts, managing tags, handling contact form
//! submissions, retrieving references, and managing activity streams.
//! The module also contains various helper functions for query building,
//! data serialization/deserialization, and error handling.
//!
//! All database operations are wrapped with a retry mechanism to enhance resilience.

// Suppresses the `leptos::server_fn::error::NoCustomError` deprecation, used
// pervasively here via `server_error(..)`, the
// idiomatic error type for leptos 0.8 server functions. server_fn 0.9 removes
// the `WrappedServerError` variant; drop this allow during the leptos 0.9
// upgrade and migrate to the new custom-error API.
#![allow(deprecated)]

extern crate alloc;
use alloc::collections::BTreeMap;
use leptos::prelude::{ServerFnError, server};
use leptos::server_fn::codec::GetUrl;
use serde::{Deserialize, Serialize};

#[cfg(feature = "ssr")]
use leptos::server_fn::error::NoCustomError;
#[cfg(feature = "ssr")]
use shared_utils::{
    RetryConfig, is_valid_email, is_valid_slug, is_valid_tag, retry_async, sanitize_html,
};

use crate::types::{Activity, Post, Reference};

/// Page size of [`select_activities`]. A shorter page is the last one.
pub const ACTIVITIES_PER_PAGE: usize = 10;

/// Activities listed under each project by [`select_project_activities`].
#[cfg(feature = "ssr")]
const ACTIVITIES_PER_PROJECT: usize = 3;

/// Maximum slug length accepted before a database lookup.
#[cfg(feature = "ssr")]
const MAX_SLUG_LEN: usize = 200;

/// Maximum tag length accepted before a database lookup.
#[cfg(feature = "ssr")]
const MAX_TAG_LEN: usize = 100;

/// The database handle from the request context.
#[cfg(feature = "ssr")]
fn database() -> std::sync::Arc<surrealdb::Surreal<surrealdb::engine::remote::http::Client>> {
    leptos::prelude::expect_context::<crate::types::AppState>().db
}

#[cfg(feature = "ssr")]
fn server_error(message: impl Into<String>) -> ServerFnError {
    ServerFnError::<NoCustomError>::ServerError(message.into())
}

#[cfg(feature = "ssr")]
fn database_error(error: impl std::fmt::Display) -> ServerFnError {
    server_error(format!("Database error: {error}"))
}

#[cfg(feature = "ssr")]
fn query_error(error: impl std::fmt::Display) -> ServerFnError {
    server_error(format!("Query error: {error}"))
}

/// Fetches a list of blog posts from the database.
///
/// Posts can be filtered by a list of tags. If no tags are provided,
/// all published posts are returned. Posts are ordered by creation date (descending).
/// The `created_at` timestamp is also formatted for display.
///
/// # Arguments
///
/// * `tags` - An optional `Vec<String>` to filter posts by.
///
/// # Returns
///
/// A `Result` containing a `Vec<Post>` on success, or a `ServerFnError` on failure.
#[server(endpoint = "/posts")]
pub async fn select_posts(
    #[server(default)] tags: Vec<String>,
) -> Result<Vec<Post>, ServerFnError> {
    use chrono::{DateTime, Utc};

    let db = &*database();

    // Use parameterized queries to prevent SQL injection
    let mut posts: Vec<Post> = if tags.is_empty() {
        let mut query = retry_async("select_posts", RetryConfig::default(), || async {
            db.query(
                "SELECT *, author.* FROM post WHERE is_published = true ORDER BY created_at DESC",
            )
            .await
        })
        .await
        .map_err(database_error)?;
        query.take(0).map_err(query_error)?
    } else {
        // Validate all tags as secondary defense layer
        for tag in &tags {
            if !is_valid_tag(tag, MAX_TAG_LEN) {
                return Err(server_error(format!(
                    "Invalid tag format: '{}'",
                    tag.chars().take(50).collect::<String>()
                )));
            }
        }
        // Use parameterized query with array binding
        let mut query = retry_async("select_posts", RetryConfig::default(), || {
            let tags = tags.clone();
            async move {
                db.query("SELECT *, author.* FROM post WHERE tags CONTAINSANY $tags ORDER BY created_at DESC")
                    .bind(("tags", tags))
                    .await
            }
        })
        .await
        .map_err(database_error)?;
        query.take(0).map_err(query_error)?
    };
    for post in &mut posts.iter_mut() {
        if let Ok(parsed_date) = DateTime::parse_from_rfc3339(&post.created_at) {
            let date_time = parsed_date.with_timezone(&Utc);
            let naive_date = date_time.date_naive();
            let formatted_date = naive_date.format("%b %-d, %Y").to_string();
            post.created_at = formatted_date.into();
        }
    }

    Ok(posts)
}

/// Fetches all unique tags from published posts and returns them with their counts.
///
/// The tags are returned in a `BTreeMap` where the key is the tag name and the
/// value is the count of posts associated with that tag.
///
/// # Returns
///
/// A `Result` containing a `BTreeMap<String, usize>` on success, or a `ServerFnError` on failure.
#[server(endpoint = "/tags")]
pub async fn select_tags() -> Result<BTreeMap<String, usize>, ServerFnError> {
    let db = &*database();

    let query = "
    LET $tags = SELECT tags FROM post;
    array::flatten($tags.map(|$t| $t.tags));
    "
    .to_owned();
    let mut query = retry_async("select_tags", RetryConfig::default(), || async {
        db.query(&query).await
    })
    .await
    .map_err(database_error)?;
    let tags = query.take::<Vec<String>>(1).map_err(query_error)?;
    let mut tag_map = BTreeMap::<String, usize>::new();
    for tag in tags {
        *tag_map.entry(tag).or_insert(0) += 1;
    }

    Ok(tag_map)
}

/// Fetches a single blog post by its slug.
///
/// The post's content is processed from Markdown to HTML, and the `created_at`
/// timestamp is formatted for display.
///
/// # Arguments
///
/// * `slug` - A `String` representing the unique slug of the post.
///
/// # Returns
///
/// A `Result` containing a `Post` on success, or a `ServerFnError` if the post
/// is not found or a database error occurs.
#[server(endpoint = "/post")]
pub async fn select_post(slug: String) -> Result<Post, ServerFnError> {
    use chrono::{DateTime, Utc};
    use markdown::process_markdown;

    let db = &*database();

    // Validate slug format as secondary defense layer
    if !is_valid_slug(&slug, MAX_SLUG_LEN) {
        return Err(server_error(format!(
            "Invalid slug format: '{}'",
            slug.chars().take(50).collect::<String>()
        )));
    }

    // Use parameterized query to prevent SQL injection
    let mut query = retry_async("select_post", RetryConfig::default(), || {
        let slug = slug.clone();
        async move {
            db.query("SELECT *, author.* FROM post WHERE slug = $slug")
                .bind(("slug", slug))
                .await
        }
    })
    .await
    .map_err(database_error)?;
    let post: Vec<Post> = query.take(0).map_err(query_error)?;
    let mut post = match post.first() {
        Some(first_post) => first_post.clone(),
        None => {
            return Err(ServerFnError::Request(
                "Failed to retrieve first post".to_owned(),
            ));
        }
    };

    let date_time = DateTime::parse_from_rfc3339(&post.created_at)?.with_timezone(&Utc);
    let naive_date = date_time.date_naive();
    let formatted_date = naive_date.format("%b %-d").to_string();
    post.created_at = formatted_date.into();
    post.body = process_markdown(&post.body)?;

    Ok(post)
}

/// Increments the `total_views` count for a specific post.
///
/// # Arguments
///
/// * `id` - A `String` representing the unique ID of the post.
///
/// # Returns
///
/// A `Result` indicating success (`()`) or a `ServerFnError` on failure.
#[server(endpoint = "/increment_views")]
pub async fn increment_views(id: String) -> Result<(), ServerFnError> {
    let db = &*database();

    // Validate id format as secondary defense layer
    if !is_valid_slug(&id, MAX_SLUG_LEN) {
        return Err(server_error(format!(
            "Invalid post id format: '{}'",
            id.chars().take(50).collect::<String>()
        )));
    }

    // Use parameterized query to prevent SQL injection
    // SurrealDB record ID syntax: type:id (e.g., post:abc123)
    retry_async("increment_views", RetryConfig::default(), || {
        let id = id.clone();
        async move {
            db.query("UPDATE type::record('post', $id) SET total_views = total_views + 1")
                .bind(("id", id))
                .await
        }
    })
    .await
    .map_err(database_error)?;

    Ok(())
}

/// Contact form submission data.
///
/// # Security
/// - The `website` field acts as a honeypot to detect automated bots.
///   Legitimate users (with browsers) won't see or fill this field.
/// - If `website` is not empty, the submission is rejected as likely bot traffic.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ContactRequest {
    pub name: String,
    pub email: String,
    pub subject: String,
    pub message: String,
    /// Honeypot field - should be empty for legitimate submissions.
    /// Bots often auto-fill all fields, so we check this server-side.
    #[serde(default)]
    pub website: Option<String>,
}

/// Validates a contact-form email address, returning its normalized (trimmed,
/// lowercased) form.
///
/// Delegates to [`is_valid_email`], the canonical rule in `shared_utils`.
#[cfg(feature = "ssr")]
fn validate_contact_email(input: &str) -> Result<String, String> {
    if !is_valid_email(input) {
        return Err("Invalid email format".to_string());
    }
    Ok(input.trim().to_lowercase())
}

/// Sanitizes a required contact-form field: trims, HTML-escapes, and enforces
/// non-empty plus a maximum length. `field` labels the field in error messages.
#[cfg(feature = "ssr")]
fn sanitize_required_field(value: &str, field: &str, max_len: usize) -> Result<String, String> {
    let sanitized = sanitize_html(value.trim());
    if sanitized.is_empty() {
        return Err(format!("{field} cannot be empty"));
    }
    if sanitized.len() > max_len {
        return Err(format!("{field} too long (max {max_len} characters)"));
    }
    Ok(sanitized)
}

/// Handles contact form submissions by sending an email.
///
/// This function constructs an email from the `ContactRequest` data and attempts
/// to send it using an SMTP transport. It includes an exponential backoff retry
/// mechanism to enhance reliability in case of transient email sending failures.
///
/// SMTP configuration (host, user, password) is loaded from environment variables.
///
/// # Security
///
/// - All user inputs are sanitized to prevent XSS in email clients
/// - Email format is validated before processing
/// - Honeypot field is checked for bot detection
///
/// # Arguments
///
/// * `data` - A `ContactRequest` struct containing the sender's details and message.
///
/// # Returns
///
/// A `Result` indicating success (`()`) or a `ServerFnError` on failure (e.g.,
/// SMTP configuration issues, email sending failures after retries).
#[server(endpoint = "/contact")]
pub async fn contact(data: ContactRequest) -> Result<(), ServerFnError> {
    use lettre::{
        AsyncSmtpTransport, AsyncTransport as _, Message, Tokio1Executor,
        message::header::ContentType, transport::smtp::authentication::Credentials,
    };
    use std::env;

    // Anti-bot protection: Validate honeypot field.
    // Legitimate users won't see or fill this field, but bots often auto-fill all fields.
    if let Some(ref website) = data.website
        && !website.is_empty()
    {
        tracing::warn!("Contact form rejected: honeypot field was filled (likely bot)");
        // Return success to avoid tipping off bots - they think it worked
        return Ok(());
    }

    // Validate and sanitize all user inputs to prevent XSS in email clients
    let validated_email = validate_contact_email(&data.email).map_err(server_error)?;

    let sanitized_name = sanitize_required_field(&data.name, "Name", 100).map_err(server_error)?;
    let sanitized_subject =
        sanitize_required_field(&data.subject, "Subject", 200).map_err(server_error)?;
    let sanitized_message =
        sanitize_required_field(&data.message, "Message", 5000).map_err(server_error)?;

    let mailer = AsyncSmtpTransport::<Tokio1Executor>::relay(&env::var("SMTP_HOST")?)?
        .credentials(Credentials::new(
            env::var("SMTP_USER")?,
            env::var("SMTP_PASSWORD")?,
        ))
        .build::<Tokio1Executor>();

    // Build email body using sanitized inputs
    let email_body = format!(
        "From: {} ({})\n\nMessage:\n{}",
        sanitized_name, validated_email, sanitized_message
    );

    let email = Message::builder()
        .from(env::var("SMTP_USER")?.parse()?)
        .to(env::var("SMTP_USER")?.parse()?)
        .subject(format!("{} - {}", validated_email, sanitized_subject))
        .header(ContentType::TEXT_PLAIN)
        .body(email_body)?;

    // Send the email with exponential backoff (200ms base, 10s cap, 3 attempts),
    // sharing the same retry/logging path as every database operation.
    match retry_async("contact_email", RetryConfig::new(200, 10, 3), || async {
        mailer.send(email.clone()).await
    })
    .await
    {
        Ok(response) => {
            tracing::info!("Email sent successfully: {response:?}");
            Ok(())
        }
        Err(email_err) => {
            tracing::error!("Failed to send email after retries: {email_err:?}");
            Err(ServerFnError::from(email_err))
        }
    }
}

/// Fetches a list of published references from the database.
///
/// References are ordered by creation date (descending).
///
/// # Returns
///
/// A `Result` containing a `Vec<Reference>` on success, or a `ServerFnError` on failure.
#[server(endpoint = "/references")]
pub async fn select_references() -> Result<Vec<Reference>, ServerFnError> {
    let db = &*database();

    let query_str = "SELECT * from reference WHERE is_published = true ORDER BY created_at DESC;";
    let mut query = retry_async("select_references", RetryConfig::default(), || async {
        db.query(query_str).await
    })
    .await
    .map_err(database_error)?;
    let references = query.take::<Vec<Reference>>(0).map_err(query_error)?;
    Ok(references)
}

/// The GitHub repository a URL points into, as `https://github.com/owner/name`
/// in lower case. `None` for anything else.
#[cfg(feature = "ssr")]
fn github_repo(url: &str) -> Option<String> {
    let url = url.trim().to_lowercase();
    let host_and_path = url.split_once("://")?.1;
    let path = host_and_path
        .strip_prefix("www.")
        .unwrap_or(host_and_path)
        .strip_prefix("github.com/")?;
    let mut parts = path.split(['/', '?', '#']).filter(|part| !part.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    Some(format!("https://github.com/{owner}/{name}"))
}

/// The newest activities whose source is in each reference's repository, keyed
/// by the reference's URL. References without any are left out.
#[cfg(feature = "ssr")]
async fn query_project_activities<C: surrealdb::Connection>(
    db: &surrealdb::Surreal<C>,
) -> Result<BTreeMap<String, Vec<Activity>>, Box<surrealdb::Error>> {
    let urls: Vec<String> = db
        .query("SELECT VALUE url FROM reference WHERE is_published = true")
        .await
        .map_err(Box::new)?
        .take(0)
        .map_err(Box::new)?;
    let (urls, repos): (Vec<String>, Vec<String>) = urls
        .into_iter()
        .filter_map(|url| github_repo(&url).map(|repo| (url, repo)))
        .unzip();
    let activities: Vec<Vec<Activity>> = db
        .query(
            "RETURN $repos.map(|$repo| (
                SELECT * FROM activity
                WHERE string::starts_with(string::lowercase(source ?? '') + '/', $repo + '/')
                ORDER BY created_at DESC LIMIT $limit
            ))",
        )
        .bind(("repos", repos))
        .bind(("limit", ACTIVITIES_PER_PROJECT))
        .await
        .map_err(Box::new)?
        .take(0)
        .map_err(Box::new)?;
    Ok(urls
        .into_iter()
        .zip(activities)
        .filter(|(_, activities)| !activities.is_empty())
        .collect())
}

/// Fetches the latest activities of each published project on GitHub.
///
/// # Returns
///
/// Activities by [`Reference::url`], newest first, or a `ServerFnError` on failure.
#[server(prefix = "/api", endpoint = "project_activities", input = GetUrl)]
pub async fn select_project_activities() -> Result<BTreeMap<String, Vec<Activity>>, ServerFnError> {
    let db = &*database();
    retry_async("select_project_activities", RetryConfig::default(), || {
        query_project_activities(db)
    })
    .await
    .map_err(database_error)
}

/// Inserts an `Activity` record using SurrealDB's native API.
///
/// Generic over the connection type so the same insert logic serves both the
/// production `Surreal<Client>` path and the in-memory `Surreal<Any>` used in
/// tests. When `activity.id` is set it is converted to a `RecordId` and used as
/// the record key; otherwise the record is created in the `activity` table.
#[cfg(feature = "ssr")]
async fn insert_activity<C: surrealdb::Connection>(
    db: &surrealdb::Surreal<C>,
    activity: Activity,
) -> Result<(), Box<surrealdb::Error>> {
    let _: Option<Activity> = if let Some(id) = activity.id.clone() {
        // The id is specified in the create call, so drop it from the content.
        let mut content_activity = activity.clone();
        content_activity.id = None;

        db.create::<Option<Activity>>(id)
            .content(content_activity)
            .await
            .map_err(Box::new)?
    } else {
        db.create::<Option<Activity>>("activity")
            .content(activity)
            .await
            .map_err(Box::new)?
    };
    Ok(())
}

/// Fetches one page of activity records, newest first. Shared by the
/// `select_activities` server function and the tests (mirrors `insert_activity`).
#[cfg(feature = "ssr")]
async fn query_activities_page<C: surrealdb::Connection>(
    db: &surrealdb::Surreal<C>,
    page: usize,
) -> Result<Vec<Activity>, Box<surrealdb::Error>> {
    let start = page * ACTIVITIES_PER_PAGE;
    db.query("SELECT * FROM activity ORDER BY created_at DESC LIMIT $limit START $start")
        .bind(("limit", ACTIVITIES_PER_PAGE))
        .bind(("start", start))
        .await
        .map_err(Box::new)?
        .take(0)
        .map_err(Box::new)
}

/// Creates a new activity record in the database.
///
/// # Arguments
///
/// * `api_key` - Must equal the server's `ACTIVITY_API_KEY`.
/// * `activity` - The record to create.
///
/// # Returns
///
/// A `ServerFnError` if the key is wrong or unset, or the database write fails.
#[server(prefix = "/api/activities", endpoint = "create")]
pub async fn create_activity(
    api_key: String,
    activity: crate::types::Activity,
) -> Result<(), ServerFnError> {
    // Verify the caller-supplied API key against the server-side secret.
    let expected_key = std::env::var("ACTIVITY_API_KEY").unwrap_or_default();
    if expected_key.is_empty() || api_key != expected_key {
        return Err(server_error(
            "Forbidden: invalid or missing API key".to_string(),
        ));
    }

    let db = &*database();

    retry_async("create_activity", RetryConfig::default(), || {
        insert_activity(db, activity.clone())
    })
    .await
    .map_err(database_error)
}

/// Selects activity records from the database with pagination.
///
/// This server function constructs a SurrealQL `SELECT` query to fetch a page
/// of activity records, ordered by creation date. It includes a retry mechanism
/// for database operations and deserializes the raw SurrealDB `Value`s into
/// `Activity` structs.
///
/// # Arguments
///
/// * `page` - The 0-indexed page number of activities to retrieve.
///
/// # Returns
///
/// A `Result` containing a `Vec<Activity>` on success, or a `ServerFnError` on failure
/// (e.g., database error, deserialization failure).
#[server(prefix = "/api", endpoint = "activities", input = GetUrl)]
pub async fn select_activities(
    #[server(default)] page: usize,
) -> Result<Vec<crate::types::Activity>, ServerFnError> {
    let db = &*database();

    let activities: Vec<Activity> =
        retry_async("select_activities", RetryConfig::default(), || async {
            query_activities_page(db, page).await
        })
        .await
        .map_err(database_error)?;

    Ok(activities)
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use surrealdb::Surreal;
    use surrealdb::engine::any::Any;
    use surrealdb::types::RecordId;

    // Slug, tag and email rules are tested in `shared_utils`.

    #[test]
    fn contact_fields_are_normalized_and_bounded() {
        assert_eq!(
            validate_contact_email("  Ada@Example.COM ").as_deref(),
            Ok("ada@example.com")
        );
        assert!(validate_contact_email("not-an-email").is_err());

        assert_eq!(
            sanitize_required_field(" <b>Hi</b> ", "Name", 100).as_deref(),
            Ok(sanitize_html("<b>Hi</b>").as_str())
        );
        assert!(
            !sanitize_required_field("<b>", "Name", 100)
                .unwrap()
                .contains('<')
        );
        assert!(sanitize_required_field("   ", "Name", 100).is_err());
        assert!(sanitize_required_field("abcdef", "Name", 5).is_err());
    }

    /// In-memory database with the real `activity` table definition.
    async fn activity_db() -> Surreal<Any> {
        let db: Surreal<Any> = Surreal::init();
        db.connect("memory").await.unwrap();
        db.use_ns("test").use_db("test").await.unwrap();
        db.query("DEFINE TABLE activity SCHEMALESS; DEFINE TABLE reference SCHEMALESS")
            .await
            .unwrap();
        db
    }

    fn activity(id: &str, content: &str, created_at: &str) -> Activity {
        Activity {
            id: Some(RecordId::new("activity", id)),
            content: content.to_string(),
            created_at: created_at.to_string().into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn activities_round_trip_unchanged() {
        let db = activity_db().await;
        let long = "x".repeat(10_000);
        for (i, (content, tags, source)) in [
            ("plain", vec![], None),
            (
                "",
                vec!["rust", "web"],
                Some("https://example.com/?a=1&b=2"),
            ),
            (
                "'quotes' \"and\" ; DROP -- <b>&",
                vec!["日本語"],
                Some("not a url"),
            ),
            ("áéí 🚀", vec!["español", ""], Some("")),
            (long.as_str(), vec!["long"], None),
        ]
        .into_iter()
        .enumerate()
        {
            let expected = Activity {
                tags: tags.into_iter().map(String::from).collect(),
                source: source.map(String::from),
                ..activity(&format!("a{i}"), content, "2023-01-01T12:00:00Z")
            };
            insert_activity(&db, expected.clone()).await.unwrap();

            let stored: Option<Activity> = db.select(("activity", format!("a{i}"))).await.unwrap();
            assert_eq!(stored, Some(expected));
        }
    }

    #[test]
    fn github_repo_ignores_case_and_everything_after_the_name() {
        for url in [
            "https://github.com/Ada/Engine",
            "http://www.github.com/ada/engine.git",
            " https://github.com/ada/engine/pull/7?x=1 ",
            "https://github.com/ada/engine#readme",
        ] {
            assert_eq!(
                github_repo(url).as_deref(),
                Some("https://github.com/ada/engine"),
                "{url}"
            );
        }
        for url in [
            "",
            "https://github.com/ada",
            "https://example.com/github.com/ada/engine",
            "https://github.com.example.com/ada/engine",
        ] {
            assert_eq!(github_repo(url), None, "{url}");
        }
    }

    #[tokio::test]
    async fn projects_list_only_their_own_latest_activities() {
        let db = activity_db().await;
        db.query(
            "CREATE reference SET url = 'https://github.com/Ada/Engine/', is_published = true;
             CREATE reference SET url = 'https://github.com/ada/quiet', is_published = true;
             CREATE reference SET url = 'https://github.com/ada/hidden', is_published = false;
             CREATE reference SET url = 'https://example.com', is_published = true;",
        )
        .await
        .unwrap()
        .check()
        .unwrap();
        for (i, source) in [
            Some("https://github.com/ada/engine"),
            Some("https://github.com/ada/engine/pull/1"),
            Some("https://github.com/Ada/engine/pull/2"),
            Some("https://github.com/ada/engine/pull/3"),
            Some("https://github.com/ada/engine-two/pull/4"),
            Some("https://github.com/ada/hidden/pull/5"),
            None,
        ]
        .into_iter()
        .enumerate()
        {
            let row = Activity {
                source: source.map(String::from),
                ..activity(
                    &format!("a{i}"),
                    &i.to_string(),
                    &format!("2023-01-0{}T00:00:00Z", i + 1),
                )
            };
            insert_activity(&db, row).await.unwrap();
        }

        let by_url = query_project_activities(&db).await.unwrap();
        let contents: Vec<(&str, Vec<&str>)> = by_url
            .iter()
            .map(|(url, rows)| {
                (
                    url.as_str(),
                    rows.iter().map(|a| a.content.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            contents,
            [("https://github.com/Ada/Engine/", vec!["3", "2", "1"])]
        );
    }

    #[tokio::test]
    async fn activity_without_id_gets_one() {
        let db = activity_db().await;
        let mut unsaved = activity("ignored", "auto", "2023-01-01T12:00:00Z");
        unsaved.id = None;
        insert_activity(&db, unsaved).await.unwrap();

        let page = query_activities_page(&db, 0).await.unwrap();
        assert_eq!(page.len(), 1);
        assert!(page[0].id.is_some());
    }

    #[tokio::test]
    async fn activity_pages_are_newest_first() {
        let db = activity_db().await;
        assert!(query_activities_page(&db, 0).await.unwrap().is_empty());

        let total = ACTIVITIES_PER_PAGE + 3;
        for i in 0..total {
            let created_at = format!("2023-01-01T12:{i:02}:00Z");
            insert_activity(&db, activity(&format!("a{i}"), &i.to_string(), &created_at))
                .await
                .unwrap();
        }

        let mut seen = Vec::new();
        for (page, expected_len) in [(0, ACTIVITIES_PER_PAGE), (1, 3), (2, 0)] {
            let rows = query_activities_page(&db, page).await.unwrap();
            assert_eq!(rows.len(), expected_len, "page {page}");
            seen.extend(rows.into_iter().map(|a| a.content));
        }
        let newest_first: Vec<String> = (0..total).rev().map(|i| i.to_string()).collect();
        assert_eq!(seen, newest_first);
    }
}
