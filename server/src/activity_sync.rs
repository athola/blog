//! Copies public GitHub activity and X posts into the `activity` table, which
//! `/notes` and `/references` read.
//!
//! Each source is off until its environment variables are set. Record ids are
//! built from the source's own ids, so syncing the same item twice is harmless.

use crate::config::{Env, environment};
use app::db::{Database, query_with_retry, save_activities};
use app::types::{ActivityRow, Origin};
use reqwest::header::{ETAG, HeaderValue, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{Client, Response, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;
use surrealdb::types::RecordId;
use surrealdb::{Connection, Surreal};

type Error = Box<dyn std::error::Error + Send + Sync>;

const GITHUB_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// X bills for every post read, so it is polled less often.
const X_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Longest text stored for one item, in characters.
const MAX_CONTENT_CHARS: usize = 200;

/// Whose X posts to store, and the key to read them. Half of the pair is a
/// mistake, and so is a handle in place of the number.
fn x_account(env: &Env) -> Option<(u64, String)> {
    let (author, token) = (env("X_USER_ID"), env("X_BEARER_TOKEN"));
    if author.is_none() && token.is_none() {
        return None;
    }
    let author = author.and_then(|author| author.trim().parse().ok());
    let account = author.zip(token.map(|token| token.trim().to_string()));
    if account.is_none() {
        tracing::warn!(
            "X activity is not synced. It needs X_USER_ID, which is a number, and X_BEARER_TOKEN."
        );
    }
    account
}

/// Starts a background task for each configured source.
pub fn spawn(db: &Database) {
    let http = match Client::builder()
        .user_agent("blog-activity-sync")
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(http) => http,
        Err(err) => {
            tracing::error!("Activity sync is off, no HTTP client: {}", describe(&err));
            return;
        }
    };

    if let Some(user) = environment("GITHUB_ACTIVITY_USER") {
        let mut github = GitHub::new(http.clone(), "https://api.github.com", user.trim());
        github.token = environment("GITHUB_ACTIVITY_TOKEN").map(|token| token.trim().to_string());
        tracing::info!("Syncing GitHub activity");
        let db = db.clone();
        tokio::spawn(async move {
            loop {
                report("GitHub", github.sync(&db.current()).await);
                tokio::time::sleep(GITHUB_INTERVAL).await;
            }
        });
    }

    if let Some((author, token)) = x_account(&environment) {
        let x = X {
            http,
            api: "https://api.x.com".to_string(),
            author,
            token,
        };
        tracing::info!("Syncing X activity");
        let db = db.clone();
        tokio::spawn(async move {
            loop {
                report("X", x.sync(&db.current()).await);
                tokio::time::sleep(X_INTERVAL).await;
            }
        });
    }
}

fn report(source: &str, result: Result<usize, Error>) {
    match result {
        Ok(0) => {}
        Ok(count) => tracing::info!("Synced {count} new {source} activities"),
        Err(err) => tracing::warn!(
            "{source} activity sync failed, will retry: {}",
            describe(&*err)
        ),
    }
}

/// An error with its causes. The outermost one often says little.
fn describe(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text = format!("{text}: {error}");
        cause = error.source();
    }
    text
}

/// Turns an answer that reports a failure into an error with the start of its
/// text, which usually names the reason.
async fn successful(response: Response) -> Result<Response, Error> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let path = response.url().path().to_string();
    let text = response.text().await.unwrap_or_default();
    Err(format!("{path} answered {status}: {}", shorten(&text)).into())
}

/// Whether the source wants to be left alone for now.
fn is_rate_limited(response: &Response) -> bool {
    let headers = response.headers();
    match response.status() {
        StatusCode::TOO_MANY_REQUESTS => true,
        StatusCode::FORBIDDEN => {
            headers.contains_key(RETRY_AFTER)
                || headers
                    .get("x-ratelimit-remaining")
                    .is_some_and(|remaining| remaining == "0")
        }
        _ => false,
    }
}

/// The ids of a source's items that are stored already.
async fn stored_ids<C: Connection>(
    db: &Surreal<C>,
    origin: Origin,
) -> Result<HashSet<String>, Error> {
    let prefix = origin.key_prefix();
    let keys: Vec<String> = query_with_retry("stored_activity_keys", || async {
        let query = "SELECT VALUE <string>record::id(id) FROM activity
             WHERE string::starts_with(<string>record::id(id), $prefix)";
        let mut result = db.query(query).bind(("prefix", prefix)).await?;
        Ok(result.take(0)?)
    })
    .await?;
    Ok(keys
        .iter()
        .filter_map(|key| key.strip_prefix(prefix))
        .map(String::from)
        .collect())
}

fn record_id(origin: Origin, id: &str) -> RecordId {
    RecordId::new("activity", format!("{}{id}", origin.key_prefix()))
}

fn shorten(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MAX_CONTENT_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_CONTENT_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

struct GitHub {
    http: Client,
    api: String,
    user: String,
    token: Option<String>,
    etag: Option<HeaderValue>,
    /// Ids of events that are stored or were deliberately skipped.
    handled: HashSet<String>,
}

#[derive(Deserialize)]
struct Event {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    repo: EventRepo,
    #[serde(default)]
    payload: Value,
    created_at: String,
}

#[derive(Deserialize)]
struct EventRepo {
    name: String,
}

/// Where an item's title comes from. GitHub leaves some out of the event.
#[derive(Debug, PartialEq)]
enum Title {
    Known(String),
    PullRequest(u64),
    Commit(String),
}

#[derive(Debug, PartialEq)]
struct Summary {
    action: &'static str,
    title: Title,
    url: String,
}

/// Picks the events worth showing. Comments, reviews, branches and the like
/// are dropped because they would bury everything else.
fn summarize(event: &Event) -> Option<Summary> {
    let payload = &event.payload;
    let text = |pointer: &str| {
        payload
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let repo_url = format!("https://github.com/{}", event.repo.name);
    let action = text("/action");

    let (action, title, url) = match (event.kind.as_str(), action.as_str()) {
        ("PullRequestEvent", "opened" | "merged") => {
            let number = payload.get("number")?.as_u64()?;
            let action = if action == "opened" {
                "Opened a pull request in"
            } else {
                "Merged a pull request in"
            };
            let url = format!("{repo_url}/pull/{number}");
            (action, Title::PullRequest(number), url)
        }
        ("IssuesEvent", "opened") => (
            "Opened an issue in",
            Title::Known(text("/issue/title")),
            text("/issue/html_url"),
        ),
        ("ReleaseEvent", "published") => {
            let name = text("/release/name");
            let title = if name.is_empty() {
                text("/release/tag_name")
            } else {
                name
            };
            ("Released", Title::Known(title), text("/release/html_url"))
        }
        ("PublicEvent", _) => ("Open-sourced", Title::Known(String::new()), repo_url),
        ("CreateEvent", _) if text("/ref_type") == "repository" => {
            ("Created", Title::Known(text("/description")), repo_url)
        }
        ("PushEvent", _)
            if matches!(
                text("/ref").as_str(),
                "refs/heads/main" | "refs/heads/master"
            ) =>
        {
            let head = text("/head");
            let url = format!("{repo_url}/commit/{head}");
            ("Pushed to", Title::Commit(head), url)
        }
        _ => return None,
    };
    Some(Summary { action, title, url })
}

/// Whether a commit landed through a pull request, which has its own event.
fn is_from_pull_request(subject: &str) -> bool {
    subject.starts_with("Merge ")
        || subject
            .strip_suffix(')')
            .and_then(|rest| rest.rsplit_once("(#"))
            .is_some_and(|(_, number)| number.parse::<u64>().is_ok())
}

/// Why a title is missing.
enum LookupError {
    /// Asking for more would only make it worse.
    RateLimited(Error),
    Other(Error),
}

impl<E: Into<Error>> From<E> for LookupError {
    fn from(error: E) -> Self {
        Self::Other(error.into())
    }
}

impl GitHub {
    fn new(http: Client, api: &str, user: &str) -> Self {
        Self {
            http,
            api: api.to_string(),
            user: user.to_string(),
            token: None,
            etag: None,
            handled: HashSet::new(),
        }
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        let request = self.http.get(format!("{}{path}", self.api));
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    /// Stores new events and returns how many there were.
    async fn sync<C: Connection>(&mut self, db: &Surreal<C>) -> Result<usize, Error> {
        // Must stay on `/public`: with a token, `/events` also lists private repositories.
        let mut request = self.get(&format!("/users/{}/events/public?per_page=100", self.user));
        if let Some(etag) = &self.etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        let response = request.send().await?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(0);
        }
        let response = successful(response).await?;
        let etag = response.headers().get(ETAG).cloned();
        let events: Vec<Value> = response.json().await?;

        self.handled.extend(stored_ids(db, Origin::GitHub).await?);
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        let mut unreadable = 0;
        let mut failure = None;
        for event in events {
            let Ok(event) = serde_json::from_value::<Event>(event) else {
                unreadable += 1;
                continue;
            };
            if self.handled.contains(&event.id) {
                continue;
            }
            let Some(summary) = summarize(&event) else {
                continue;
            };
            match self.activity(&event, summary).await {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => skipped.push(event.id),
                Err(LookupError::RateLimited(err)) => {
                    failure = Some(err);
                    break;
                }
                // The others may still work. This one gets another try later.
                Err(LookupError::Other(err)) => failure = Some(err),
            }
        }
        if unreadable > 0 {
            tracing::warn!("{unreadable} GitHub events have an unknown form");
        }

        let count = rows.len();
        if count > 0 {
            save_activities(db, rows).await?;
        }
        self.handled.extend(skipped);
        if let Some(err) = failure {
            return Err(format!("{count} new, but not all: {}", describe(&*err)).into());
        }
        // Only now, so that a failed sync is not answered with "not modified".
        self.etag = etag;
        Ok(count)
    }

    /// Builds the row for an event, or `None` if it should not be shown.
    async fn activity(
        &self,
        event: &Event,
        summary: Summary,
    ) -> Result<Option<ActivityRow>, LookupError> {
        let repo = &event.repo.name;
        let title = match summary.title {
            Title::Known(title) => title,
            Title::PullRequest(number) => {
                let path = format!("/repos/{repo}/pulls/{number}");
                match self.lookup(&path, "/title").await? {
                    Some(title) => title,
                    None => return Ok(None),
                }
            }
            Title::Commit(sha) => {
                let path = format!("/repos/{repo}/commits/{sha}");
                match self.lookup(&path, "/commit/message").await? {
                    Some(message) => {
                        let subject = message.lines().next().unwrap_or_default().to_string();
                        if is_from_pull_request(&subject) {
                            return Ok(None);
                        }
                        subject
                    }
                    None => return Ok(None),
                }
            }
        };

        let mut content = format!("{} {repo}", summary.action);
        if !title.is_empty() {
            content = format!("{content}: {title}");
        }
        Ok(Some(ActivityRow {
            id: record_id(Origin::GitHub, &event.id),
            content: shorten(&content),
            tags: repo
                .rsplit('/')
                .next()
                .map(String::from)
                .into_iter()
                .collect(),
            source: Some(summary.url),
            created_at: event.created_at.clone().into(),
        }))
    }

    /// Reads one text field, or `None` if the item no longer exists.
    async fn lookup(&self, path: &str, pointer: &str) -> Result<Option<String>, LookupError> {
        let response = self.get(path).send().await?;
        if matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            return Ok(None);
        }
        if is_rate_limited(&response) {
            let error = format!("rate limited, {}", response.status());
            return Err(LookupError::RateLimited(error.into()));
        }
        let body: Value = successful(response).await?.json().await?;
        Ok(body
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(String::from))
    }
}

struct X {
    http: Client,
    api: String,
    author: u64,
    token: String,
}

#[derive(Deserialize)]
struct Timeline {
    #[serde(default)]
    data: Vec<XPost>,
    #[serde(default)]
    errors: Vec<Value>,
}

#[derive(Deserialize)]
struct XPost {
    id: String,
    text: String,
    created_at: String,
}

impl X {
    /// Stores posts newer than the newest stored one and returns how many.
    async fn sync<C: Connection>(&self, db: &Surreal<C>) -> Result<usize, Error> {
        let newest = stored_ids(db, Origin::X)
            .await?
            .iter()
            .filter_map(|id| id.parse::<u64>().ok())
            .max();
        let mut query = vec![
            ("exclude", "replies,retweets".to_string()),
            ("tweet.fields", "created_at".to_string()),
        ];
        match newest {
            Some(id) => {
                query.push(("since_id", id.to_string()));
                query.push(("max_results", "100".to_string()));
            }
            // Every post read is billed, so the first sync takes only a few.
            None => query.push(("max_results", "10".to_string())),
        }

        let response = self
            .http
            .get(format!("{}/2/users/{}/tweets", self.api, self.author))
            .query(&query)
            .bearer_auth(&self.token)
            .send()
            .await?;
        let timeline: Timeline = successful(response).await?.json().await?;
        if timeline.data.is_empty()
            && let Some(error) = timeline.errors.first()
        {
            return Err(error.to_string().into());
        }

        let rows: Vec<_> = timeline
            .data
            .into_iter()
            .map(|post| ActivityRow {
                id: record_id(Origin::X, &post.id),
                // The API escapes these three characters in post text.
                content: shorten(
                    &post
                        .text
                        .replace("&lt;", "<")
                        .replace("&gt;", ">")
                        .replace("&amp;", "&"),
                ),
                tags: vec![],
                source: Some(format!("https://x.com/i/web/status/{}", post.id)),
                created_at: post.created_at.into(),
            })
            .collect();
        let count = rows.len();
        if count > 0 {
            save_activities(db, rows).await?;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::tests::with;
    use app::types::Activity;
    use axum::Router;
    use axum::extract::{RawQuery, State};
    use axum::http::{HeaderMap, Uri};
    use axum::response::{IntoResponse as _, Response};
    use reqwest::header::AUTHORIZATION;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use surrealdb::engine::any::Any;

    /// Database with the real `activity` table.
    async fn database() -> Surreal<Any> {
        let db: Surreal<Any> = Surreal::init();
        db.connect("memory").await.unwrap();
        db.use_ns("test").use_db("test").await.unwrap();
        db.query(include_str!(
            "../../migrations/0004_add_activity_table.surql"
        ))
        .await
        .unwrap()
        .check()
        .unwrap();
        db
    }

    async fn stored(db: &Surreal<Any>) -> Vec<ActivityRow> {
        db.query("SELECT * FROM activity ORDER BY created_at ASC")
            .await
            .unwrap()
            .take(0)
            .unwrap()
    }

    /// Path and query, `Authorization` and `If-None-Match` of each request.
    type Requests = Arc<Mutex<Vec<(String, String, String)>>>;
    type Routes = Arc<Vec<(&'static str, Value)>>;

    /// Serves `routes` by path and records every request. Unknown paths get 404,
    /// a null body stands for a rate-limited 403, and `false` for any other 403.
    async fn api(routes: Vec<(&'static str, Value)>) -> (String, Requests) {
        async fn handle(
            State((routes, requests)): State<(Routes, Requests)>,
            uri: Uri,
            RawQuery(query): RawQuery,
            headers: HeaderMap,
        ) -> Response {
            let header = |name| {
                let value = headers.get(name).map(|value| value.to_str().unwrap());
                value.unwrap_or_default().to_string()
            };
            let etag = header(IF_NONE_MATCH);
            requests.lock().unwrap().push((
                format!("{}?{}", uri.path(), query.unwrap_or_default()),
                header(AUTHORIZATION),
                etag.clone(),
            ));
            if etag == "\"v1\"" {
                return StatusCode::NOT_MODIFIED.into_response();
            }
            match routes.iter().find(|(path, _)| *path == uri.path()) {
                Some((_, Value::Null)) => {
                    (StatusCode::FORBIDDEN, [("x-ratelimit-remaining", "0")]).into_response()
                }
                Some((_, Value::Bool(false))) => {
                    (StatusCode::FORBIDDEN, "no access to this one").into_response()
                }
                Some((_, body)) => ([(ETAG, "\"v1\"")], axum::Json(body.clone())).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
        let requests = Requests::default();
        let app = Router::new()
            .fallback(handle)
            .with_state((Arc::new(routes), Arc::clone(&requests)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, requests)
    }

    fn event(id: u32, kind: &str, payload: Value) -> Value {
        json!({
            "id": id.to_string(), "type": kind, "repo": { "name": "ada/engine" },
            "payload": payload, "created_at": format!("2026-01-01T00:00:{id:02}Z"),
        })
    }

    const EVENTS: &str = "/users/ada/events/public";

    #[tokio::test]
    async fn github_events_become_activities_once() {
        let db = database().await;
        let (url, requests) = api(vec![
            (
                EVENTS,
                json!([
                    event(1, "PullRequestEvent", json!({"action": "opened", "number": 7})),
                    event(2, "PullRequestEvent", json!({"action": "merged", "number": 7})),
                    event(3, "PullRequestEvent", json!({"action": "closed", "number": 7})),
                    event(4, "IssuesEvent", json!({"action": "opened", "issue": {
                        "title": "It <b>breaks</b>", "html_url": "https://github.com/ada/engine/issues/8"}})),
                    event(5, "ReleaseEvent", json!({"action": "published", "release": {
                        "name": null, "tag_name": "v1.0", "html_url": "https://github.com/ada/engine/releases/tag/v1.0"}})),
                    event(6, "PushEvent", json!({"ref": "refs/heads/main", "head": "aaa"})),
                    event(7, "PushEvent", json!({"ref": "refs/heads/main", "head": "bbb"})),
                    event(8, "PushEvent", json!({"ref": "refs/heads/topic", "head": "ccc"})),
                    event(9, "PullRequestReviewCommentEvent", json!({"action": "created"})),
                    event(10, "CreateEvent", json!({"ref_type": "branch"})),
                    event(11, "PublicEvent", json!({})),
                    // Deleted since, so there is nothing to link to.
                    event(12, "PullRequestEvent", json!({"action": "opened", "number": 404})),
                    {"unexpected": true},
                ]),
            ),
            ("/repos/ada/engine/pulls/7", json!({"title": "Add steam"})),
            ("/repos/ada/engine/commits/aaa", json!({"commit": {"message": "Fix valve\n\nDetails"}})),
            ("/repos/ada/engine/commits/bbb", json!({"commit": {"message": "Add steam (#7)"}})),
        ])
        .await;
        let mut github = GitHub::new(Client::new(), &url, "ada");

        assert_eq!(github.sync(&db).await.unwrap(), 6);
        let rows = stored(&db).await;
        let expected = [
            ("Opened a pull request in ada/engine: Add steam", "/pull/7"),
            ("Merged a pull request in ada/engine: Add steam", "/pull/7"),
            (
                "Opened an issue in ada/engine: It <b>breaks</b>",
                "/issues/8",
            ),
            ("Released ada/engine: v1.0", "/releases/tag/v1.0"),
            ("Pushed to ada/engine: Fix valve", "/commit/aaa"),
            ("Open-sourced ada/engine", ""),
        ];
        let actual: Vec<_> = rows
            .iter()
            .map(|row| (row.content.as_str(), row.source.clone().unwrap()))
            .collect();
        let expected = expected
            .map(|(content, path)| (content, format!("https://github.com/ada/engine{path}")));
        assert_eq!(actual, expected);
        assert_eq!(Activity::from(rows[0].clone()).origin, Some(Origin::GitHub));
        assert_eq!(rows[0].tags, ["engine"]);
        assert_eq!(rows[0].created_at.0, "2026-01-01T00:00:01Z");

        // Unchanged feed: one conditional request, no lookups.
        requests.lock().unwrap().clear();
        assert_eq!(github.sync(&db).await.unwrap(), 0);
        {
            let requests = requests.lock().unwrap();
            let [(_, authorization, etag)] = requests.as_slice() else {
                panic!("{requests:?}");
            };
            assert_eq!((authorization.as_str(), etag.as_str()), ("", "\"v1\""));
        }

        // Nor are there any for skipped events when the feed has changed.
        requests.lock().unwrap().clear();
        github.etag = None;
        assert_eq!(github.sync(&db).await.unwrap(), 0);
        assert_eq!(requests.lock().unwrap().len(), 1);

        // After a restart, stored events are not looked up or stored again.
        requests.lock().unwrap().clear();
        let mut restarted = GitHub::new(Client::new(), &url, "ada");
        restarted.token = Some("secret".to_string());
        assert_eq!(restarted.sync(&db).await.unwrap(), 0);
        for (address, authorization, _) in requests.lock().unwrap().iter() {
            assert!(!address.contains("/pulls/7"), "{address}");
            assert_eq!(authorization, "Bearer secret");
        }
        assert_eq!(stored(&db).await, rows);
    }

    #[tokio::test]
    async fn github_keeps_partial_results_and_retries_after_a_failure() {
        let db = database().await;
        let events = json!([
            event(2, "PublicEvent", json!({})),
            event(
                1,
                "PullRequestEvent",
                json!({"action": "opened", "number": 7})
            ),
        ]);
        let (limited, _) = api(vec![
            (EVENTS, events.clone()),
            ("/repos/ada/engine/pulls/7", Value::Null),
        ])
        .await;
        let mut github = GitHub::new(Client::new(), &limited, "ada");
        assert!(github.sync(&db).await.is_err());
        assert_eq!(stored(&db).await.len(), 1);

        let (recovered, _) = api(vec![
            (EVENTS, events),
            ("/repos/ada/engine/pulls/7", json!({"title": "Add steam"})),
        ])
        .await;
        github.api = recovered;
        assert_eq!(github.sync(&db).await.unwrap(), 1);
        assert_eq!(stored(&db).await.len(), 2);
    }

    /// One event that can't be read must not hold up the ones after it.
    #[tokio::test]
    async fn github_stops_only_when_it_is_rate_limited() {
        for (answer, stored_events) in [(Value::Null, 0), (json!(false), 1)] {
            let db = database().await;
            let (url, _) = api(vec![
                (
                    EVENTS,
                    json!([
                        event(
                            2,
                            "PullRequestEvent",
                            json!({"action": "opened", "number": 7})
                        ),
                        event(1, "PublicEvent", json!({})),
                    ]),
                ),
                ("/repos/ada/engine/pulls/7", answer),
            ])
            .await;
            let mut github = GitHub::new(Client::new(), &url, "ada");
            let error = github.sync(&db).await.unwrap_err().to_string();
            assert!(error.contains("403"), "{error}");
            assert_eq!(stored(&db).await.len(), stored_events, "{error}");
            assert_eq!(github.etag, None, "so that the event is seen again");
        }
    }

    #[test]
    fn half_an_x_account_is_no_account() {
        assert_eq!(x_account(&with(&[])), None);
        assert_eq!(x_account(&with(&[("X_USER_ID", "42")])), None);
        assert_eq!(
            x_account(&with(&[("X_USER_ID", " 42 "), ("X_BEARER_TOKEN", "t")])),
            Some((42, "t".to_string()))
        );
        assert_eq!(
            x_account(&with(&[("X_USER_ID", "@ada"), ("X_BEARER_TOKEN", "t")])),
            None
        );
    }

    #[test]
    fn pull_request_commits_are_recognized() {
        assert!(is_from_pull_request("Add steam (#7)"));
        assert!(is_from_pull_request("Merge pull request #7 from ada/topic"));
        assert!(!is_from_pull_request("Fix valve (again)"));
        assert!(!is_from_pull_request("Fix #7"));
    }

    #[test]
    fn long_text_is_shortened_on_character_boundaries() {
        assert_eq!(shorten(" short "), "short");
        let long = shorten(&"é".repeat(500));
        assert_eq!(long.chars().count(), MAX_CONTENT_CHARS);
        assert!(long.ends_with('…'));
    }

    #[tokio::test]
    async fn x_posts_become_activities_and_only_newer_ones_are_requested() {
        let db = database().await;
        // As numbers 9 < 10, but not as text.
        let (url, requests) = api(vec![(
            "/2/users/42/tweets",
            json!({"data": [
                {"id": "10", "text": "Rust &amp; steam &lt;3", "created_at": "2026-01-02T00:00:00.000Z"},
                {"id": "9", "text": "First", "created_at": "2026-01-01T00:00:00.000Z"},
            ], "meta": {"result_count": 2}}),
        )])
        .await;
        let mut x = X {
            http: Client::new(),
            api: url,
            author: 42,
            token: "secret".to_string(),
        };
        assert_eq!(x.sync(&db).await.unwrap(), 2);
        let rows = stored(&db).await;
        assert_eq!(rows[1].content, "Rust & steam <3");
        assert_eq!(
            rows[1].source.as_deref(),
            Some("https://x.com/i/web/status/10")
        );
        assert_eq!(Activity::from(rows[1].clone()).origin, Some(Origin::X));

        x.sync(&db).await.unwrap();
        let requests = requests.lock().unwrap().clone();
        let (first, authorization, _) = &requests[0];
        assert_eq!(authorization, "Bearer secret");
        assert!(first.contains("exclude=replies%2Cretweets"), "{first}");
        assert!(
            first.contains("max_results=10"),
            "posts cost money: {first}"
        );
        assert!(!first.contains("since_id"));
        assert!(requests[1].0.contains("since_id=10"), "{}", requests[1].0);
        assert_eq!(stored(&db).await, rows);

        let (empty, _) = api(vec![(
            "/2/users/42/tweets",
            json!({"meta": {"result_count": 0}}),
        )])
        .await;
        x.api = empty;
        assert_eq!(x.sync(&db).await.unwrap(), 0);

        let (failing, _) = api(vec![(
            "/2/users/42/tweets",
            json!({"errors": [{"title": "Not Found Error"}]}),
        )])
        .await;
        x.api = failing;
        assert!(x.sync(&db).await.is_err());
    }
}
