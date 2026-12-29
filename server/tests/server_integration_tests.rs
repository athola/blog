//! Boots the real `server` binary against a real SurrealDB with every file in
//! `migrations/` applied, then exercises it over HTTP.
//!
//! Needs the `surreal` CLI on PATH. Without it the tests are skipped locally,
//! and fail when `CI` is set so a missing install cannot pass unnoticed.

use reqwest::{Client, Response, StatusCode, redirect::Policy};
use serde_json::Value;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const API_KEY: &str = "integration-test-key";
const STARTUP_TIMEOUT: Duration = Duration::from_secs(60);

/// Kills the child process when the test ends, including on panic.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct TestServer {
    url: String,
    database_url: String,
    /// Does not follow redirects, so tests can assert on them.
    client: Client,
    _server: Process,
    database: Process,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("server crate lives in the workspace")
        .to_path_buf()
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("free local port")
        .port()
}

/// Whether `surreal` can be run. Panics on CI if it cannot.
fn surreal_available() -> bool {
    let available = Command::new("surreal")
        .arg("version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !available {
        assert!(
            std::env::var_os("CI").is_none(),
            "the surreal CLI must be installed on CI"
        );
        eprintln!("skipping: the surreal CLI is not on PATH");
    }
    available
}

impl TestServer {
    /// Starts a database and a server, or returns `None` if `surreal` is missing.
    async fn start() -> Option<Self> {
        Self::start_with_storage("memory").await
    }

    async fn start_with_storage(storage: &str) -> Option<Self> {
        if !surreal_available() {
            return None;
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(Policy::none())
            .build()
            .expect("HTTP client");

        let database_addr = format!("127.0.0.1:{}", free_port());
        let database_url = format!("http://{database_addr}");
        let database = start_database(&client, &database_url, storage).await;

        // The login token of the site's user expires at once, so a client that
        // keeps sending the token it signed in with fails every test here.
        let define = "DEFINE NAMESPACE IF NOT EXISTS test; USE NS test; \
                      DEFINE DATABASE IF NOT EXISTS test; \
                      DEFINE USER site ON ROOT PASSWORD 'site' ROLES OWNER \
                      DURATION FOR TOKEN 1s, FOR SESSION NONE;";
        sql(&client, &database_url, define.to_string()).await;
        // Migrate before the server starts so no page renders without tables.
        for migration in migrations() {
            sql(&client, &database_url, migration).await;
        }

        // Leptos panics on the first page if hashing is on and this file is missing.
        let has_hash_file = Path::new(env!("CARGO_BIN_EXE_server"))
            .with_file_name("hash.txt")
            .exists();
        let server_addr = format!("127.0.0.1:{}", free_port());
        let url = format!("http://{server_addr}");
        let mut server = Process(
            Command::new(env!("CARGO_BIN_EXE_server"))
                .current_dir(workspace_root())
                .env("LEPTOS_SITE_ADDR", &server_addr)
                .env("LEPTOS_OUTPUT_NAME", "blog")
                .env("LEPTOS_HASH_FILES", has_hash_file.to_string())
                .env("RUST_ENV", "development")
                .env("SURREAL_ADDRESS", &database_url)
                .env("SURREAL_ROOT_USER", "site")
                .env("SURREAL_ROOT_PASS", "site")
                .env("SURREAL_NS", "test")
                .env("SURREAL_DB", "test")
                .env("ACTIVITY_API_KEY", API_KEY)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .expect("start server"),
        );

        // `/health` answers before the database is connected; the sitemap does not.
        wait_until_ok(&client, &format!("{url}/sitemap.xml"), &mut server).await;
        Some(Self {
            url,
            database_url,
            client,
            _server: server,
            database,
        })
    }

    async fn get(&self, path: &str) -> Response {
        self.client
            .get(format!("{}{path}", self.url))
            .send()
            .await
            .unwrap_or_else(|e| panic!("GET {path}: {e}"))
    }

    /// Body of a page that must return 200.
    async fn page(&self, path: &str) -> String {
        let response = self.get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "GET {path}");
        response.text().await.expect("text body")
    }

    async fn sql(&self, query: String) {
        sql(&self.client, &self.database_url, query).await;
    }

    async fn create_activity(&self, api_key: &str, content: &str, tags: &[&str]) -> StatusCode {
        let mut form = vec![
            ("api_key".to_string(), api_key.to_string()),
            ("activity[content]".to_string(), content.to_string()),
        ];
        for (i, tag) in tags.iter().enumerate() {
            form.push((format!("activity[tags][{i}]"), (*tag).to_string()));
        }
        self.client
            .post(format!("{}/api/activities/create", self.url))
            .form(&form)
            .send()
            .await
            .expect("create activity")
            .status()
    }

    async fn activities(&self, page: usize) -> Vec<Value> {
        let body = self.page(&format!("/api/activities?page={page}")).await;
        serde_json::from_str(&body).expect("JSON array of activities")
    }
}

/// Starts SurrealDB at `url` and waits until it answers.
async fn start_database(client: &Client, url: &str, storage: &str) -> Process {
    let addr = url.trim_start_matches("http://");
    let mut database = Process(
        Command::new("surreal")
            .args(["start", "--user", "root", "--pass", "root", "--log", "warn"])
            .args(["--bind", addr, storage])
            .stdin(Stdio::null())
            .spawn()
            .expect("start surreal"),
    );
    wait_until_ok(client, &format!("{url}/health"), &mut database).await;
    database
}

/// Polls `url` until it returns 200, failing early if `process` exits.
async fn wait_until_ok(client: &Client, url: &str, process: &mut Process) {
    let deadline = Instant::now() + STARTUP_TIMEOUT;
    let mut last = String::from("no response");
    while Instant::now() < deadline {
        if let Some(status) = process.0.try_wait().expect("process status") {
            panic!("process behind {url} exited early: {status}");
        }
        match client.get(url).send().await {
            Ok(response) if response.status() == StatusCode::OK => return,
            Ok(response) => last = response.status().to_string(),
            Err(e) => last = e.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("{url} not ready after {STARTUP_TIMEOUT:?}: {last}");
}

fn migrations() -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir(workspace_root().join("migrations"))
        .expect("migrations directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "surql"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("readable migration"))
        .collect()
}

/// Runs SurrealQL over HTTP and fails the test if any statement errors.
async fn sql(client: &Client, database_url: &str, query: String) {
    let body = client
        .post(format!("{database_url}/sql"))
        .basic_auth("root", Some("root"))
        .header("Accept", "application/json")
        .header("Surreal-NS", "test")
        .header("Surreal-DB", "test")
        .body(query)
        .send()
        .await
        .expect("SQL request")
        .text()
        .await
        .expect("SQL response");
    let results: Value = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    let results = results
        .as_array()
        .unwrap_or_else(|| panic!("SQL request rejected: {body}"));
    for result in results {
        assert_eq!(result["status"], "OK", "SQL statement failed: {result}");
    }
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

#[tokio::test]
async fn serves_pages_and_redirects_without_posts() {
    let Some(server) = TestServer::start().await else {
        return;
    };

    for path in [
        "/",
        "/archive",
        "/notes",
        "/about",
        "/contact",
        "/references",
        "/colophon",
    ] {
        let body = server.page(path).await;
        assert!(body.contains("<title>"), "{path} should render a document");
        assert!(body.contains("<main"), "{path} should render its content");
    }
    let missing = server.get("/no-such-page").await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(missing.text().await.unwrap().contains("<html"));

    for (from, to) in [
        ("/archive/?tag=c%2B%2B", "/archive?tag=c%2B%2B"),
        ("/post/x/", "/post/x"),
    ] {
        let moved = server.get(from).await;
        assert_eq!(moved.status(), StatusCode::PERMANENT_REDIRECT, "{from}");
        assert_eq!(header(&moved, "location"), to);
    }
    let elsewhere = server.get("//example.com/").await;
    assert_eq!(elsewhere.status(), StatusCode::NOT_FOUND);

    let moved = server.get("/activity").await;
    assert_eq!(moved.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(header(&moved, "location"), "/notes");
    for (from, to) in [
        ("/posts", "/api/posts"),
        ("/tags", "/api/tags"),
        ("/post", "/api/post"),
        ("/increment_views", "/api/increment_views"),
    ] {
        let response = server.get(from).await;
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT, "{from}");
        assert_eq!(header(&response, "location"), to);
    }

    let random = server.get("/random").await;
    assert_eq!(random.status(), StatusCode::FOUND);
    assert_eq!(header(&random, "location"), "/archive");
    assert_eq!(
        server.get("/post/nope/raw.md").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn serves_published_posts_in_pages_and_feeds() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             CREATE post:live SET title = 'Tom & Jerry', summary = 'A summary',
                 body = '# Heading\n\nSome **bold** text', tags = ['rust'],
                 author = author:ada, is_published = true, slug = 'tom-jerry';
             CREATE post:draft SET title = 'Secret Draft', summary = 'Hidden',
                 body = 'Hidden', tags = ['rust'], author = author:ada, slug = 'secret';"
                .to_string(),
        )
        .await;

    for path in ["/", "/archive"] {
        let page = server.page(path).await;
        assert!(page.contains("/post/tom-jerry"), "{path} lists the post");
        assert!(
            !page.contains("Secret Draft"),
            "{path} must not list drafts"
        );
        assert!(!page.contains("bold"), "{path} must not carry whole posts");
        assert!(!page.contains("ada@"), "{path} must not carry addresses");
    }
    let post = server.page("/post/tom-jerry").await;
    assert!(
        post.contains("<strong>bold</strong>"),
        "Markdown is rendered"
    );
    assert!(!post.contains("ada@"), "a post must not carry addresses");

    for (path, content_type, expected) in [
        ("/rss.xml", "application/rss+xml", "<rss"),
        ("/feed/rss.xml", "application/rss+xml", "<rss"),
        (
            "/feed/feed.xml",
            "application/atom+xml",
            r#"xmlns="http://www.w3.org/2005/Atom""#,
        ),
        ("/sitemap.xml", "application/xml", "<urlset"),
    ] {
        let response = server.get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(
            header(&response, "content-type").starts_with(content_type),
            "{path}"
        );
        let body = response.text().await.unwrap();
        assert!(body.contains(expected), "{path}");
        assert!(
            body.contains("https://alexthola.com/post/tom-jerry"),
            "{path} should link the post"
        );
        assert!(!body.contains("Tom & Jerry"), "{path} must escape titles");
        assert!(!body.contains("secret"), "{path} must not leak drafts");
    }

    let random = server.get("/random").await;
    assert_eq!(random.status(), StatusCode::FOUND);
    assert_eq!(header(&random, "location"), "/post/tom-jerry");

    let raw = server.get("/post/tom-jerry/raw.md").await;
    assert!(header(&raw, "content-type").starts_with("text/markdown"));
    assert!(raw.text().await.unwrap().contains("Some **bold** text"));
}

#[tokio::test]
async fn drafts_are_not_public() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    // The slug comes from the title, so the draft's address is known.
    server
        .sql(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             CREATE post:live SET title = 'Live Post', summary = 'A summary',
                 body = 'Shown', tags = ['rust'], author = author:ada, is_published = true;
             CREATE post:other SET title = 'Other Topic', summary = 'A summary',
                 body = 'Shown', tags = ['web'], author = author:ada, is_published = true;
             CREATE post:draft SET title = 'Secret Draft', summary = 'Hidden',
                 body = 'Hidden', tags = ['rust', 'unannounced'], author = author:ada;"
                .to_string(),
        )
        .await;

    let topic = server.page("/archive?tag=rust").await;
    assert!(
        topic.contains(r#"href="/post/live-post""#),
        "the topic lists its post"
    );
    assert!(
        !topic.contains(r#"href="/post/other-topic""#),
        "and no other topic's"
    );
    assert!(!topic.contains("Secret Draft"), "the topic hides drafts");
    assert!(topic.contains("rust (1)"), "drafts are not counted");
    assert!(!topic.contains("unannounced"), "no topics from drafts");

    assert_eq!(server.get("/post/live-post").await.status(), StatusCode::OK);
    for path in ["/post/secret-draft", "/post/secret-draft/raw.md"] {
        let response = server.get(path).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert!(!response.text().await.unwrap().contains("Hidden"), "{path}");
    }
}

#[tokio::test]
async fn text_from_the_address_cannot_leave_the_title() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    let page = server
        .page("/archive?tag=%3C/title%3E%3Cb%3EQ%26A%3C/b%3E")
        .await;
    assert_eq!(page.matches("</title>").count(), 1, "one title: {page}");
    assert!(page.contains("<title>Writing about &lt;/title>&lt;b>Q&amp;A&lt;/b> |"));
}

/// Browsers without JavaScript search and write through plain forms.
#[tokio::test]
async fn forms_work_without_javascript() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             CREATE post:a SET title = 'Tracing a request', summary = 'A summary',
                 body = 'Shown', tags = ['rust'], author = author:ada, is_published = true;
             CREATE post:b SET title = 'Quorum reads', summary = 'A summary',
                 body = 'Shown', tags = ['rust'], author = author:ada, is_published = true;"
                .to_string(),
        )
        .await;
    let found = server.page("/archive?q=TRACING").await;
    assert!(found.contains(r#"href="/post/tracing-a-request""#));
    assert!(!found.contains(r#"href="/post/quorum-reads""#));

    // A filled honeypot is answered like a sent message, and nothing is sent.
    let response = server
        .client
        .post(format!("{}/api/contact", server.url))
        .header("Accept", "text/html")
        .form(&[
            ("data[name]", "Bot"),
            ("data[email]", "bot@example.com"),
            ("data[subject]", "Hi"),
            ("data[message]", "Hi"),
            ("data[website]", "https://example.com"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(header(&response, "location"), "/contact?sent=true");
    let sent = server.page("/contact?sent=true").await;
    assert!(sent.contains("Message sent."));
}

/// One page loads dozens of files, and a few pages must not lock a reader out.
#[tokio::test]
async fn files_do_not_count_against_the_rate_limit() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    for _ in 0..101 {
        let figure = server.get("/public/figures/a3.svg").await;
        assert_ne!(figure.status(), StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(server.get("/colophon").await.status(), StatusCode::OK);

    for _ in 0..101 {
        server.get("/health").await;
        server.get("/random").await;
    }
    let page = server.get("/colophon").await;
    assert_eq!(page.status(), StatusCode::TOO_MANY_REQUESTS);
}

/// `leptos_meta` removes a stylesheet it manages when a page that opened with
/// extra links, such as a post, is left. The site's own must stay out of its hands.
#[tokio::test]
async fn stylesheets_are_not_managed_by_leptos_meta() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    let page = server.page("/about").await;
    let head = page.split("</head>").next().unwrap();
    let (written, managed) = head.split_once("<!--HEAD-->").expect("leptos_meta marker");
    assert_eq!(written.matches(r#"rel="stylesheet""#).count(), 2, "{head}");
    assert!(!managed.contains("stylesheet"), "{head}");
}

#[tokio::test]
async fn recovers_from_an_expired_login_and_a_database_restart() {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("db-{}", free_port()));
    let storage = format!("surrealkv://{}", directory.display());
    let Some(mut server) = TestServer::start_with_storage(&storage).await else {
        return;
    };

    // Longer than the login token lasts.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(server.get("/rss.xml").await.status(), StatusCode::OK);

    server.database.0.kill().expect("stop the database");
    server.database.0.wait().expect("database exit status");
    let started = Instant::now();
    let failed = server.get("/rss.xml").await;
    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "an outage must fail, not hang"
    );

    server.database = start_database(&server.client, &server.database_url, &storage).await;
    let deadline = Instant::now() + Duration::from_secs(20);
    while server.get("/rss.xml").await.status() != StatusCode::OK {
        assert!(Instant::now() < deadline, "the site did not reconnect");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    drop(server);
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn activities_require_the_api_key_and_paginate_newest_first() {
    let Some(server) = TestServer::start().await else {
        return;
    };

    assert!(server.activities(0).await.is_empty());
    for key in ["", "wrong"] {
        assert!(
            !server
                .create_activity(key, "rejected", &[])
                .await
                .is_success(),
            "key {key:?} must be rejected"
        );
    }
    assert!(server.activities(0).await.is_empty());

    for i in 0..12 {
        let status = server
            .create_activity(API_KEY, &format!("Note {i} 日本語 🦀"), &["rust", "web"])
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    let first = server.activities(0).await;
    let second = server.activities(1).await;
    assert_eq!((first.len(), second.len()), (10, 2));
    assert_eq!(first[0]["content"], "Note 11 日本語 🦀");
    assert_eq!(second[1]["content"], "Note 0 日本語 🦀");
    assert_eq!(first[0]["tags"], serde_json::json!(["rust", "web"]));
    assert!(server.activities(2).await.is_empty());
}

#[tokio::test]
async fn serves_the_hashed_assets_the_page_links() {
    if !workspace_root().join("target/site/pkg").is_dir() {
        eprintln!("skipping: run `cargo leptos build` to build target/site/pkg");
        return;
    }
    let Some(server) = TestServer::start().await else {
        return;
    };
    let home = server.page("/").await;
    let assets: Vec<&str> = home
        .split('"')
        .filter(|part| part.starts_with("/pkg/"))
        .collect();
    for extension in [".css", ".js", ".wasm"] {
        let asset = assets
            .iter()
            .find(|asset| asset.ends_with(extension))
            .unwrap_or_else(|| panic!("home page links no {extension} asset: {assets:?}"));
        let response = server.get(asset).await;
        assert_eq!(response.status(), StatusCode::OK, "{asset}");
        assert!(!response.bytes().await.unwrap().is_empty(), "{asset}");
    }
}
