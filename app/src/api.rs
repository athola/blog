//! The server functions: what pages read and send, also open to other programs
//! under `/api`. See wiki/API-Reference.md.

use leptos::prelude::{ServerFnError, server};
use leptos::server_fn::codec::GetUrl;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(feature = "ssr")]
use crate::{
    db::{self, query_with_retry},
    set_status,
    types::ActivityRow,
};
#[cfg(feature = "ssr")]
use axum::http::StatusCode;
#[cfg(feature = "ssr")]
use lettre::Address;
#[cfg(feature = "ssr")]
use surrealdb::{Connection, Surreal};

use crate::types::{Activity, NewActivity, Post, PostCard, Reference};

/// Page size of [`select_activities`]. A shorter page is the last one.
pub const ACTIVITIES_PER_PAGE: usize = 10;

/// The last page of [`select_activities`] anyone gets.
#[cfg(feature = "ssr")]
const LAST_ACTIVITIES_PAGE: usize = 100_000;

/// Activities listed under each project by [`select_project_activities`].
#[cfg(feature = "ssr")]
const ACTIVITIES_PER_PROJECT: usize = 3;

/// The most tags one request may ask for.
#[cfg(feature = "ssr")]
const MOST_TAGS: usize = 20;

/// The database handle from the request context.
#[cfg(feature = "ssr")]
fn database() -> std::sync::Arc<Surreal<db::Client>> {
    leptos::prelude::expect_context::<crate::types::AppState>()
        .db
        .current()
}

/// What visitors learn about a database error. The details are in the log, and
/// can name the server.
#[cfg(feature = "ssr")]
fn database_error(_: db::Error) -> ServerFnError {
    ServerFnError::new("The database didn't answer")
}

/// Lists published posts in full, newest first. With `tags`, those that have at
/// least one of them.
#[server(endpoint = "/posts")]
pub async fn select_posts(
    #[server(default)] tags: Vec<String>,
) -> Result<Vec<Post>, ServerFnError> {
    if tags.len() > MOST_TAGS {
        set_status(StatusCode::BAD_REQUEST);
        return Err(<ServerFnError>::Args(format!(
            "At most {MOST_TAGS} tags at once"
        )));
    }
    db::published_posts(&database(), &tags, None)
        .await
        .map_err(database_error)
}

/// Lists every published post, newest first, without its text or author.
#[server(prefix = "/api", endpoint = "post_cards", input = GetUrl)]
pub async fn select_post_cards() -> Result<Vec<PostCard>, ServerFnError> {
    let db = database();
    query_with_retry("select_post_cards", || async {
        let query = "SELECT title, summary, slug, tags, read_time ?? 0 AS read_time, created_at
             FROM post WHERE is_published = true AND slug != NONE ORDER BY created_at DESC";
        Ok(db.query(query).await?.take(0)?)
    })
    .await
    .map_err(database_error)
}

/// Every tag of a published post, with the number of posts that have it.
#[server(endpoint = "/tags")]
pub async fn select_tags() -> Result<BTreeMap<String, usize>, ServerFnError> {
    let db = database();
    let tags: Vec<Vec<String>> = query_with_retry("select_tags", || async {
        let query = "SELECT VALUE tags FROM post WHERE is_published = true AND slug != NONE";
        Ok(db.query(query).await?.take(0)?)
    })
    .await
    .map_err(database_error)?;
    let mut counts = BTreeMap::new();
    for tag in tags.into_iter().flatten() {
        *counts.entry(tag).or_default() += 1;
    }
    Ok(counts)
}

/// A published post by its slug, with its text as HTML. `None` if there is none.
#[server(endpoint = "/post")]
pub async fn select_post(slug: String) -> Result<Option<Post>, ServerFnError> {
    let db = database();
    let post: Option<Post> = query_with_retry("select_post", || async {
        let query = "SELECT title, summary, body, tags, slug, read_time ?? 0 AS read_time,
                created_at, updated_at, header_image, { name: author.name ?? '' } AS author
             FROM post WHERE slug = $slug AND is_published = true LIMIT 1";
        let mut result = db.query(query).bind(("slug", slug.clone())).await?;
        Ok(result.take(0)?)
    })
    .await
    .map_err(database_error)?;
    let Some(mut post) = post else {
        return Ok(None);
    };
    post.body = markdown::process_markdown(&post.body).map_err(|error| {
        tracing::error!(slug, %error, "Markdown of a post not rendered");
        ServerFnError::new("The post can't be shown")
    })?;
    Ok(Some(post))
}

/// Where the contact form leads once the message is on its way.
#[cfg(feature = "ssr")]
const MESSAGE_SENT: &str = "/contact?sent=true";

/// A message from the contact form.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ContactRequest {
    pub name: String,
    pub email: String,
    pub subject: String,
    pub message: String,
    /// Hidden from people. Programs that fill in every field give themselves away.
    #[serde(default)]
    pub website: Option<String>,
}

/// The parts of a message, checked.
#[cfg(feature = "ssr")]
#[derive(Debug, PartialEq)]
struct Letter {
    name: String,
    email: Address,
    subject: String,
    message: String,
}

#[cfg(feature = "ssr")]
impl Letter {
    /// # Errors
    ///
    /// Tells the sender what is wrong with a field.
    fn new(data: &ContactRequest) -> Result<Self, String> {
        // Every mail server takes ASCII, and visitors have no address without a dot.
        let email = data
            .email
            .trim()
            .parse::<Address>()
            .ok()
            .filter(|address| address.domain().contains('.') && data.email.is_ascii())
            .ok_or("That email address doesn't look right.")?;
        Ok(Self {
            name: required(&data.name, "Name", 100, &[])?,
            email,
            subject: required(&data.subject, "Subject", 200, &[])?,
            message: required(&data.message, "Message", 5000, &['\n', '\t'])?,
        })
    }

    /// The text of the mail. Mail programs show it as it is.
    fn text(&self) -> String {
        format!("From: {} ({})\n\n{}\n", self.name, self.email, self.message)
    }
}

/// Checks a field and removes the space around it. Of the control characters,
/// only `allowed` may be in it.
#[cfg(feature = "ssr")]
fn required(value: &str, field: &str, longest: usize, allowed: &[char]) -> Result<String, String> {
    // Browsers send "\r\n" for a line break, but count it as one character.
    let value = value.replace("\r\n", "\n").trim().to_string();
    if value.is_empty() {
        return Err(format!("{field} is empty."));
    }
    if value.chars().count() > longest {
        return Err(format!(
            "{field} is too long. The limit is {longest} characters."
        ));
    }
    if value
        .chars()
        .any(|c| c.is_control() && !allowed.contains(&c))
    {
        return Err(format!("{field} contains a character that can't be sent."));
    }
    Ok(value)
}

/// Whether the browser sent a plain form, without the app. It is led back to
/// the page, which a status of its own would prevent.
#[cfg(feature = "ssr")]
fn is_plain_form() -> bool {
    leptos::prelude::use_context::<axum::http::request::Parts>()
        .and_then(|request| {
            let accept = request.headers.get(axum::http::header::ACCEPT)?;
            Some(accept.to_str().ok()?.contains("text/html"))
        })
        .unwrap_or_default()
}

/// Mails a message from the contact form to the site's owner.
///
/// # Errors
///
/// `ServerFnError::Args` tells the sender which field to change. Any other error
/// is ours, and the log has the details.
#[server(endpoint = "/contact")]
pub async fn contact(data: ContactRequest) -> Result<(), ServerFnError> {
    if data.website.as_ref().is_some_and(|text| !text.is_empty()) {
        tracing::warn!("Contact message dropped: a program filled in the hidden field");
        // Looks like success, so that the program doesn't try something else.
        leptos_axum::redirect(MESSAGE_SENT);
        return Ok(());
    }
    let letter = Letter::new(&data).map_err(|problem| {
        if !is_plain_form() {
            set_status(StatusCode::BAD_REQUEST);
        }
        <ServerFnError>::Args(problem)
    })?;
    send(&letter).await.map_err(|error| {
        tracing::error!(error, "Contact message not sent");
        ServerFnError::new("The message wasn't sent")
    })?;
    tracing::info!("Contact message sent");
    leptos_axum::redirect(MESSAGE_SENT);
    Ok(())
}

/// Hands a message to the mail server, for the account's own mailbox.
///
/// # Errors
///
/// Says why, for the log.
#[cfg(feature = "ssr")]
async fn send(letter: &Letter) -> Result<(), String> {
    use core::time::Duration;
    use lettre::message::{Mailbox, header::ContentType};
    use lettre::transport::smtp::{self, authentication::Credentials};
    use lettre::{AsyncSmtpTransport, AsyncTransport as _, Message, Tokio1Executor};
    use shared_utils::{RetryConfig, retry_async};

    let setting = |name: &str| match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(format!("{name} is not set")),
    };
    let (host, user) = (setting("SMTP_HOST")?, setting("SMTP_USER")?);
    let own: Mailbox = user
        .parse()
        .map_err(|error| format!("SMTP_USER is not an email address: {error}"))?;
    let mail = Message::builder()
        .from(own.clone())
        .to(own)
        .reply_to(Mailbox::new(
            Some(letter.name.clone()),
            letter.email.clone(),
        ))
        .subject(format!("{} - {}", letter.email, letter.subject))
        .header(ContentType::TEXT_PLAIN)
        .body(letter.text())
        .map_err(|error| error.to_string())?;
    let mailer = AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
        .map_err(|error| format!("SMTP_HOST: {error}"))?
        .credentials(Credentials::new(user, setting("SMTP_PASSWORD")?))
        .timeout(Some(Duration::from_secs(10)))
        .build::<Tokio1Executor>();

    // Only when the server asks for it. After a lost answer, the message may
    // have been delivered.
    let delivery = retry_async(
        "contact_mail",
        RetryConfig::new(500, 2, 2),
        smtp::Error::is_transient,
        || mailer.send(mail.clone()),
    );
    match tokio::time::timeout(Duration::from_secs(20), delivery).await {
        Ok(result) => result.map(drop).map_err(|error| error.to_string()),
        Err(_) => Err("The mail server didn't answer".to_string()),
    }
}

/// Lists published projects, newest first.
#[server(endpoint = "/references")]
pub async fn select_references() -> Result<Vec<Reference>, ServerFnError> {
    let db = database();
    query_with_retry("select_references", || async {
        let query = "SELECT * FROM reference WHERE is_published = true ORDER BY created_at DESC";
        Ok(db.query(query).await?.take(0)?)
    })
    .await
    .map_err(database_error)
}

/// The GitHub repository a URL points into, as `https://github.com/owner/name`
/// in lower case, like the field `repository` of an activity. `None` for
/// anything else.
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

/// The newest activities whose source is in each project's repository, keyed
/// by the project's URL. Projects without any are left out.
#[cfg(feature = "ssr")]
async fn query_project_activities<C: Connection>(
    db: &Surreal<C>,
) -> Result<BTreeMap<String, Vec<Activity>>, db::Error> {
    let urls: Vec<String> = db
        .query("SELECT VALUE url FROM reference WHERE is_published = true")
        .await?
        .take(0)?;
    let (urls, repos): (Vec<String>, Vec<String>) = urls
        .into_iter()
        .filter_map(|url| github_repo(&url).map(|repo| (url, repo)))
        .unzip();
    let activities: Vec<Vec<ActivityRow>> = db
        .query(
            "RETURN $repos.map(|$repo| (
                SELECT * FROM activity WHERE repository = $repo
                ORDER BY created_at DESC LIMIT $limit
            ))",
        )
        .bind(("repos", repos))
        .bind(("limit", ACTIVITIES_PER_PROJECT))
        .await?
        .take(0)?;
    Ok(urls
        .into_iter()
        .zip(activities)
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(url, rows)| (url, rows.into_iter().map(Activity::from).collect()))
        .collect())
}

/// The latest activities of each published project on GitHub, newest first, by
/// [`Reference::url`].
#[server(prefix = "/api", endpoint = "project_activities", input = GetUrl)]
pub async fn select_project_activities() -> Result<BTreeMap<String, Vec<Activity>>, ServerFnError> {
    let db = database();
    query_with_retry("select_project_activities", || {
        query_project_activities(&db)
    })
    .await
    .map_err(database_error)
}

/// One page of activities, newest first.
#[cfg(feature = "ssr")]
async fn query_activities_page<C: Connection>(
    db: &Surreal<C>,
    page: usize,
) -> Result<Vec<Activity>, db::Error> {
    let start = page.min(LAST_ACTIVITIES_PAGE) * ACTIVITIES_PER_PAGE;
    let rows: Vec<ActivityRow> = db
        .query("SELECT * FROM activity ORDER BY created_at DESC LIMIT $limit START $start")
        .bind(("limit", ACTIVITIES_PER_PAGE))
        .bind(("start", start))
        .await?
        .take(0)?;
    Ok(rows.into_iter().map(Activity::from).collect())
}

/// Lists activities, newest first, [`ACTIVITIES_PER_PAGE`] at a time. The first
/// page is 0.
#[server(prefix = "/api", endpoint = "activities", input = GetUrl)]
pub async fn select_activities(
    #[server(default)] page: usize,
) -> Result<Vec<Activity>, ServerFnError> {
    let db = database();
    query_with_retry("select_activities", || query_activities_page(&db, page))
        .await
        .map_err(database_error)
}

/// Whether `supplied` is the key. Takes as long for a nearly right key as for a
/// wrong one. Without an expected key, none is right.
#[cfg(feature = "ssr")]
fn key_accepted(expected: &str, supplied: &str) -> bool {
    let differences = expected
        .bytes()
        .zip(supplied.bytes())
        .fold(0, |differences, (a, b)| differences | (a ^ b));
    !expected.is_empty()
        && expected.len() == supplied.len()
        && core::hint::black_box(differences) == 0
}

/// Adds a note.
///
/// # Errors
///
/// Answers 403 unless `api_key` is the server's `ACTIVITY_API_KEY`, and 400 if
/// `created_at` is not a time. After a database error the note may still be saved
/// once the connection returns, so the error names its record.
#[server(prefix = "/api/activities", endpoint = "create")]
pub async fn create_activity(api_key: String, activity: NewActivity) -> Result<(), ServerFnError> {
    use surrealdb::types::{Datetime, RecordId, RecordIdKey, ToSql as _};

    let expected = std::env::var("ACTIVITY_API_KEY").unwrap_or_default();
    if expected.is_empty() {
        tracing::error!("ACTIVITY_API_KEY is not set, so every new activity is refused");
    }
    if !key_accepted(&expected, &api_key) {
        set_status(StatusCode::FORBIDDEN);
        return Err(ServerFnError::new("The API key is missing or wrong"));
    }

    let time = &activity.created_at;
    if !time.is_empty() && time.parse::<Datetime>().is_err() {
        set_status(StatusCode::BAD_REQUEST);
        return Err(ServerFnError::Args(
            "created_at needs the form 2026-12-30T12:00:00Z".to_string(),
        ));
    }

    // Chosen here, so that a retry can't save the note twice.
    let id = RecordId::new("activity", RecordIdKey::rand());
    let name = id.to_sql();
    let row = ActivityRow {
        id,
        content: activity.content,
        tags: activity.tags,
        source: activity.source,
        created_at: activity.created_at,
    };
    db::save_activities(&database(), vec![row])
        .await
        .map_err(|_| {
            ServerFnError::new(format!(
                "The database didn't answer. The note may still be saved, as {name}"
            ))
        })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::db::tests::database;
    use surrealdb::types::RecordId;

    fn message(text: &str) -> ContactRequest {
        ContactRequest {
            name: " Ada O'Hara ".to_string(),
            email: " Ada@Example.com ".to_string(),
            subject: "Hi".to_string(),
            message: text.to_string(),
            website: None,
        }
    }

    #[test]
    fn a_message_arrives_as_it_was_typed() {
        let letter =
            Letter::new(&message("I'm <b>here</b>:\r\n\thttps://example.com/?a&b")).unwrap();
        assert_eq!(
            letter.text(),
            "From: Ada O'Hara (Ada@Example.com)\n\n\
             I'm <b>here</b>:\n\thttps://example.com/?a&b\n"
        );
    }

    #[test]
    fn unacceptable_fields_are_named() {
        let problem = |change: fn(&mut ContactRequest)| {
            let mut data = message("Hi");
            change(&mut data);
            Letter::new(&data).unwrap_err()
        };
        assert!(problem(|data| data.name = " \r\n ".into()).starts_with("Name is empty"));
        assert!(problem(|data| data.subject = "a\nb".into()).starts_with("Subject contains"));
        assert!(problem(|data| data.message = "\u{1b}[31m".into()).starts_with("Message contains"));
        assert!(problem(|data| data.message = "x".repeat(5001)).contains("5000"));
        // Characters, not bytes, and a line break is one of them.
        assert!(Letter::new(&message(&"é\r\n".repeat(2500))).is_ok());
    }

    #[test]
    fn only_addresses_that_mail_can_reach_are_accepted() {
        let accepted = |address: &str| {
            let mut data = message("Hi");
            data.email = address.to_string();
            Letter::new(&data).is_ok()
        };
        for address in ["user+tag@sub.example.com", "  User@Example.COM  "] {
            assert!(accepted(address), "{address}");
        }
        for address in [
            "",
            "no",
            "user@",
            "@example.com",
            "user@@example.com",
            "user@domain",
            "user@.com",
            "user.@example.com",
            "a..b@example.com",
            "user<script>@example.com",
            "a@example.com\nBcc: b@example.com",
            "jos\u{e9}@example.com",
        ] {
            assert!(!accepted(address), "{address:?}");
        }
    }

    #[test]
    fn only_the_configured_key_is_accepted() {
        assert!(key_accepted("secret", "secret"));
        for supplied in ["", "secre", "secrets", "Secret"] {
            assert!(!key_accepted("secret", supplied), "{supplied}");
        }
        assert!(!key_accepted("", ""), "an unset key must not open the door");
    }

    fn activity(id: &str, content: &str, created_at: &str) -> ActivityRow {
        ActivityRow {
            id: RecordId::new("activity", id),
            content: content.to_string(),
            tags: vec![],
            source: None,
            created_at: created_at.to_string().into(),
        }
    }

    #[tokio::test]
    async fn activities_round_trip_unchanged() {
        let db = database().await;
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
            let expected = ActivityRow {
                tags: tags.into_iter().map(String::from).collect(),
                source: source.map(String::from),
                ..activity(&format!("a{i}"), content, "2023-01-01T12:00:00Z")
            };
            // Twice, as after a lost answer.
            for _ in 0..2 {
                db::save_activities(&db, vec![expected.clone()])
                    .await
                    .unwrap();
            }
            let stored: Option<ActivityRow> =
                db.select(("activity", format!("a{i}"))).await.unwrap();
            assert_eq!(stored, Some(expected));
        }
    }

    #[tokio::test]
    async fn an_activity_without_a_time_is_from_now() {
        let db = database().await;
        db::save_activities(&db, vec![activity("a", "Hi", "")])
            .await
            .unwrap();
        let page = query_activities_page(&db, 0).await.unwrap();
        assert!(page[0].created_at.starts_with("20"), "{page:?}");
    }

    #[tokio::test]
    async fn activities_the_database_refuses_are_an_error() {
        let db = database().await;
        let refused = db::save_activities(&db, vec![activity("a", "Hi", "2026-12-30")]).await;
        assert!(refused.is_err());
    }

    #[tokio::test]
    async fn saving_again_changes_nothing() {
        let db = database().await;
        for content in ["first", "second"] {
            let row = activity("a", content, "2023-01-01T12:00:00Z");
            db::save_activities(&db, vec![row]).await.unwrap();
        }
        let page = query_activities_page(&db, 0).await.unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].content, "first");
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
        let db = database().await;
        db.query(
            "LET $project = { title: 'P', description: 'D', tags: [], tech_stack: [],
                 teck_stack_percentage: [], is_published: true };
             CREATE reference CONTENT $project + { url: 'https://github.com/Ada/Engine/' };
             CREATE reference CONTENT $project + { url: 'https://github.com/ada/quiet' };
             CREATE reference CONTENT $project + { url: 'https://github.com/ada/hidden',
                 is_published: false };
             CREATE reference CONTENT $project + { url: 'https://example.com' };",
        )
        .await
        .unwrap()
        .check()
        .unwrap();
        let rows = [
            Some("https://github.com/ada/engine"),
            Some("https://github.com/ada/engine/pull/1"),
            Some("https://github.com/Ada/engine?tab=readme"),
            Some("https://github.com/ada/engine/pull/3"),
            Some("https://github.com/ada/engine-two/pull/4"),
            Some("https://github.com/ada/hidden/pull/5"),
            None,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, source)| ActivityRow {
            source: source.map(String::from),
            ..activity(
                &format!("a{i}"),
                &i.to_string(),
                &format!("2023-01-0{}T00:00:00Z", i + 1),
            )
        })
        .collect();
        db::save_activities(&db, rows).await.unwrap();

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
    async fn activity_pages_are_newest_first() {
        let db = database().await;
        assert!(query_activities_page(&db, 0).await.unwrap().is_empty());

        let total = ACTIVITIES_PER_PAGE + 3;
        let rows = (0..total)
            .map(|i| {
                activity(
                    &format!("a{i}"),
                    &i.to_string(),
                    &format!("2023-01-01T12:{i:02}:00Z"),
                )
            })
            .collect();
        db::save_activities(&db, rows).await.unwrap();

        let mut seen = Vec::new();
        for (page, expected_len) in [(0, ACTIVITIES_PER_PAGE), (1, 3), (2, 0), (usize::MAX, 0)] {
            let rows = query_activities_page(&db, page).await.unwrap();
            assert_eq!(rows.len(), expected_len, "page {page}");
            seen.extend(rows.into_iter().map(|a| a.content));
        }
        let newest_first: Vec<String> = (0..total).rev().map(|i| i.to_string()).collect();
        assert_eq!(seen, newest_first);
    }
}
