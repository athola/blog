//! Copies public GitHub activity and X posts into the `activity` table, which
//! `/notes` and `/references` read.
//!
//! Each source is off until its environment variables are set. Record ids are
//! built from the source's own ids, so syncing the same item twice is harmless.

use app::db::{QUERY_DEADLINE, within_deadline};
use app::types::{Activity, GITHUB_ID_PREFIX, X_ID_PREFIX};
use reqwest::header::{AUTHORIZATION, ETAG, HeaderValue, IF_NONE_MATCH};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use surrealdb::types::RecordId;
use surrealdb::{Connection, Surreal};

type Error = Box<dyn std::error::Error + Send + Sync>;

const GITHUB_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// X bills for every post read, so it is polled less often.
const X_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Longest text stored for one item, in characters.
const MAX_CONTENT_CHARS: usize = 200;

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Starts a background task for each configured source.
pub fn spawn<C: Connection>(db: &Arc<Surreal<C>>) {
    let http = match Client::builder()
        .user_agent("blog-activity-sync")
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(http) => http,
        Err(err) => {
            tracing::error!("Activity sync is off, no HTTP client: {err}");
            return;
        }
    };

    if let Some(user) = env("GITHUB_ACTIVITY_USER") {
        let mut github = GitHub::new(http.clone(), "https://api.github.com", &user);
        github.token = env("GITHUB_ACTIVITY_TOKEN");
        let db = Arc::clone(db);
        tokio::spawn(async move {
            loop {
                report("GitHub", github.sync(&db).await);
                tokio::time::sleep(GITHUB_INTERVAL).await;
            }
        });
    }

    if let (Some(user_id), Some(token)) = (env("X_USER_ID"), env("X_BEARER_TOKEN")) {
        let x = X {
            http,
            api: "https://api.x.com".to_string(),
            user_id,
            token,
        };
        let db = Arc::clone(db);
        tokio::spawn(async move {
            loop {
                report("X", x.sync(&db).await);
                tokio::time::sleep(X_INTERVAL).await;
            }
        });
    }
}

fn report(source: &str, result: Result<usize, Error>) {
    match result {
        Ok(0) => {}
        Ok(count) => tracing::info!("Synced {count} new {source} activities"),
        Err(err) => tracing::warn!("{source} activity sync failed, will retry: {err}"),
    }
}

/// Saves activities, leaving any that already exist untouched.
async fn store<C: Connection>(db: &Surreal<C>, rows: Vec<Activity>) -> Result<usize, Error> {
    let count = rows.len();
    if count > 0 {
        within_deadline("store_activities", QUERY_DEADLINE, async {
            db.query("INSERT IGNORE INTO activity $rows RETURN NONE")
                .bind(("rows", rows))
                .await?
                .check()
        })
        .await?;
    }
    Ok(count)
}

/// Record keys already stored that start with `prefix`.
async fn stored_keys<C: Connection>(db: &Surreal<C>, prefix: &str) -> Result<Vec<String>, Error> {
    let keys = within_deadline("stored_activity_keys", QUERY_DEADLINE, async {
        db.query(
            "SELECT VALUE <string>record::id(id) FROM activity \
             WHERE string::starts_with(<string>record::id(id), $prefix)",
        )
        .bind(("prefix", prefix.to_string()))
        .await?
        .take(0)
    })
    .await?;
    Ok(keys)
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
    /// Record keys that are stored or were deliberately skipped.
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
    PullRequest,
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
        ("PullRequestEvent", "opened" | "merged") => (
            if action == "opened" {
                "Opened a pull request in"
            } else {
                "Merged a pull request in"
            },
            Title::PullRequest,
            format!("{repo_url}/pull/{}", payload.get("number")?.as_u64()?),
        ),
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
        let response = response.error_for_status()?;
        let etag = response.headers().get(ETAG).cloned();
        let events: Vec<Value> = response.json().await?;

        self.handled
            .extend(stored_keys(db, GITHUB_ID_PREFIX).await?);
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        let mut failure = None;
        for event in events {
            let Ok(event) = serde_json::from_value::<Event>(event) else {
                continue;
            };
            let key = format!("{GITHUB_ID_PREFIX}{}", event.id);
            if self.handled.contains(&key) {
                continue;
            }
            let Some(summary) = summarize(&event) else {
                continue;
            };
            match self.activity(&key, event, summary).await {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => skipped.push(key),
                // Most likely the rate limit: keep what we have and stop asking.
                Err(err) => {
                    failure = Some(err);
                    break;
                }
            }
        }

        let count = store(db, rows).await?;
        self.handled.extend(skipped);
        if let Some(err) = failure {
            return Err(err);
        }
        // Only now, so that a failed sync is not answered with "not modified".
        self.etag = etag;
        Ok(count)
    }

    /// Builds the row for an event, or `None` if it should not be shown.
    async fn activity(
        &self,
        key: &str,
        event: Event,
        summary: Summary,
    ) -> Result<Option<Activity>, Error> {
        let repo = event.repo.name;
        let title = match summary.title {
            Title::Known(title) => title,
            Title::PullRequest => {
                let number = summary.url.rsplit('/').next().unwrap_or_default();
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
        Ok(Some(Activity {
            id: Some(RecordId::new("activity", key)),
            content: shorten(&content),
            tags: repo
                .rsplit('/')
                .next()
                .map(String::from)
                .into_iter()
                .collect(),
            source: Some(summary.url),
            created_at: event.created_at.into(),
        }))
    }

    /// Reads one text field, or `None` if the item no longer exists.
    async fn lookup(&self, path: &str, pointer: &str) -> Result<Option<String>, Error> {
        let response = self.get(path).send().await?;
        if matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            return Ok(None);
        }
        let body: Value = response.error_for_status()?.json().await?;
        Ok(body
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(String::from))
    }
}

struct X {
    http: Client,
    api: String,
    user_id: String,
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
        let newest = stored_keys(db, X_ID_PREFIX)
            .await?
            .iter()
            .filter_map(|key| key.strip_prefix(X_ID_PREFIX)?.parse::<u64>().ok())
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

        let mut token = HeaderValue::from_str(&format!("Bearer {}", self.token))?;
        token.set_sensitive(true);
        let timeline: Timeline = self
            .http
            .get(format!("{}/2/users/{}/tweets", self.api, self.user_id))
            .query(&query)
            .header(AUTHORIZATION, token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if timeline.data.is_empty()
            && let Some(error) = timeline.errors.first()
        {
            return Err(error.to_string().into());
        }

        let rows = timeline
            .data
            .into_iter()
            .map(|post| Activity {
                id: Some(RecordId::new(
                    "activity",
                    format!("{X_ID_PREFIX}{}", post.id),
                )),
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
        store(db, rows).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::{RawQuery, State};
    use axum::http::{HeaderMap, Uri};
    use axum::response::{IntoResponse as _, Response};
    use serde_json::json;
    use std::sync::Mutex;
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

    async fn stored(db: &Surreal<Any>) -> Vec<Activity> {
        db.query("SELECT * FROM activity ORDER BY created_at ASC")
            .await
            .unwrap()
            .take(0)
            .unwrap()
    }

    type Requests = Arc<Mutex<Vec<String>>>;
    type Routes = Arc<Vec<(&'static str, Value)>>;

    /// Serves `routes` by path and records every request. Unknown paths get 404,
    /// and a null body stands for a rate-limited 403.
    async fn api(routes: Vec<(&'static str, Value)>) -> (String, Requests) {
        async fn handle(
            State((routes, requests)): State<(Routes, Requests)>,
            uri: Uri,
            RawQuery(query): RawQuery,
            headers: HeaderMap,
        ) -> Response {
            requests
                .lock()
                .unwrap()
                .push(format!("{}?{}", uri.path(), query.unwrap_or_default()));
            if headers
                .get(IF_NONE_MATCH)
                .is_some_and(|etag| etag == "\"v1\"")
            {
                return StatusCode::NOT_MODIFIED.into_response();
            }
            match routes.iter().find(|(path, _)| *path == uri.path()) {
                Some((_, Value::Null)) => StatusCode::FORBIDDEN.into_response(),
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
        assert_eq!(rows[0].origin(), Some("GitHub"));
        assert_eq!(rows[0].tags, ["engine"]);
        assert_eq!(rows[0].created_at.0, "2026-01-01T00:00:01Z");

        // Unchanged feed: one conditional request, no lookups.
        requests.lock().unwrap().clear();
        assert_eq!(github.sync(&db).await.unwrap(), 0);
        assert_eq!(requests.lock().unwrap().len(), 1);

        // After a restart, stored events are not looked up or stored again.
        requests.lock().unwrap().clear();
        let mut restarted = GitHub::new(Client::new(), &url, "ada");
        assert_eq!(restarted.sync(&db).await.unwrap(), 0);
        assert!(
            !requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.contains("/pulls/7"))
        );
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
            user_id: "42".to_string(),
            token: "secret".to_string(),
        };
        assert_eq!(x.sync(&db).await.unwrap(), 2);
        let rows = stored(&db).await;
        assert_eq!(rows[1].content, "Rust & steam <3");
        assert_eq!(
            rows[1].source.as_deref(),
            Some("https://x.com/i/web/status/10")
        );
        assert_eq!(rows[1].origin(), Some("X"));

        x.sync(&db).await.unwrap();
        let requests = requests.lock().unwrap().clone();
        assert!(!requests[0].contains("since_id"));
        assert!(requests[1].contains("since_id=10"), "{}", requests[1]);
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
