//! Boots the real `server` binary against a real SurrealDB with every file in
//! `migrations/` applied, then exercises it over HTTP.
//!
//! Needs the `surreal` CLI, version 3, on PATH. Set `SKIP_SERVER_TESTS` to do
//! without these tests. CI ignores that.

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

/// Whether to run tests that need `surreal`. Panics if it is missing or too old,
/// because skipped tests look like passed ones. `SKIP_SERVER_TESTS` allows that.
fn surreal_available() -> bool {
    if std::env::var_os("SKIP_SERVER_TESTS").is_some() && std::env::var_os("CI").is_none() {
        eprintln!("skipping: SKIP_SERVER_TESTS is set");
        return false;
    }
    let output = Command::new("surreal").arg("version").output();
    let version = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    assert!(
        matches!(&version, Ok(version) if version.starts_with("3.")),
        "SurrealDB 3 must be on PATH (make install-surrealdb), or SKIP_SERVER_TESTS set: {version:?}"
    );
    true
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

        let (mut server, url) = start_server(&database_url, &[]);
        // `/health` answers before the database is connected.
        wait_until_ok(&client, &format!("{url}/ready"), &mut server).await;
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

    /// What is between the header and the footer of a page that must return 200.
    async fn content(&self, path: &str) -> String {
        let page = self.page(path).await;
        let content = page
            .split_once("<main")
            .and_then(|(_, rest)| rest.split_once("</main>"))
            .unwrap_or_else(|| panic!("{path} has no content: {page}"))
            .0;
        assert!(!content.contains("didn't load"), "{path}: {content}");
        content.to_string()
    }

    async fn post_form(&self, path: &str, accept: &str, form: &[(&str, &str)]) -> Response {
        self.client
            .post(format!("{}{path}", self.url))
            .header("Accept", accept)
            .form(form)
            .send()
            .await
            .unwrap_or_else(|e| panic!("POST {path}: {e}"))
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

/// Starts the site with a database at `database_url`, whether or not there is one.
/// `settings` replace the usual ones.
fn start_server(database_url: &str, settings: &[(&str, &str)]) -> (Process, String) {
    // Leptos panics on the first page if hashing is on and this file is missing.
    let has_hash_file = Path::new(env!("CARGO_BIN_EXE_server"))
        .with_file_name("hash.txt")
        .exists();
    let address = format!("127.0.0.1:{}", free_port());
    let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
    // Set to nothing, which keeps the server from reading them in a `.env` file.
    // The tests must not send mail or ask other sites for anything.
    for name in [
        "GITHUB_ACTIVITY_USER",
        "GITHUB_ACTIVITY_TOKEN",
        "X_USER_ID",
        "X_BEARER_TOKEN",
        "SMTP_HOST",
        "SMTP_USER",
        "SMTP_PASSWORD",
    ] {
        command.env(name, "");
    }
    let server = command
        .current_dir(workspace_root())
        .env("LEPTOS_SITE_ADDR", &address)
        .env("LEPTOS_OUTPUT_NAME", "blog")
        .env("LEPTOS_HASH_FILES", has_hash_file.to_string())
        .env("RUST_ENV", "development")
        .env("SURREAL_ADDRESS", database_url)
        .env("SURREAL_ROOT_USER", "site")
        .env("SURREAL_ROOT_PASS", "site")
        .env("SURREAL_NS", "test")
        .env("SURREAL_DB", "test")
        .env("ACTIVITY_API_KEY", API_KEY)
        .envs(settings.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("start server");
    (Process(server), format!("http://{address}"))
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
        let content = server.content(path).await;
        assert!(content.contains("<h1"), "{path} should have a heading");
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
    let random = server.get("/random").await;
    assert_eq!(random.status(), StatusCode::SEE_OTHER);
    assert_eq!(header(&random, "location"), "/archive");
    assert_eq!(header(&random, "cache-control"), "no-store");
    for path in ["/post/nope", "/post/nope/raw.md"] {
        assert_eq!(
            server.get(path).await.status(),
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let missing = server
        .post_form("/api/post", "application/json", &[("slug", "nope")])
        .await;
    assert_eq!(missing.status(), StatusCode::OK);
    assert_eq!(missing.text().await.unwrap(), "null");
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
                 body = 'Hidden', tags = ['rust'], author = author:ada, slug = 'secret';
             FOR $i IN 0..20 {
                 CREATE post SET title = 'Draft ' + <string>$i, summary = 'Hidden',
                     body = 'Hidden', tags = [], author = author:ada;
             };"
            .to_string(),
        )
        .await;

    for path in ["/", "/archive"] {
        let content = server.content(path).await;
        assert!(content.contains(r#"href="/post/tom-jerry""#), "{path}");
        let page = server.page(path).await;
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
        assert_eq!(
            body.contains("Tom &amp; Jerry"),
            path != "/sitemap.xml",
            "{path} should have the title, escaped"
        );
        assert!(!body.contains("Tom & Jerry"), "{path} must escape titles");
        assert!(!body.contains("ada@"), "{path} must not carry addresses");
        assert!(!body.contains("secret"), "{path} must not leak drafts");
        assert!(!body.contains("/draft-"), "{path} must not leak drafts");
    }

    // Some readers don't understand compressed RSS.
    for (path, encoding) in [("/rss.xml", ""), ("/feed/feed.xml", "gzip")] {
        let request = server.client.get(format!("{}{path}", server.url));
        let feed = request.header("Accept-Encoding", "gzip").send().await;
        assert_eq!(header(&feed.unwrap(), "content-encoding"), encoding);
    }

    // One post in 22 is published, so a draft would turn up here.
    for _ in 0..5 {
        let random = server.get("/random").await;
        assert_eq!(random.status(), StatusCode::SEE_OTHER);
        assert_eq!(header(&random, "location"), "/post/tom-jerry");
    }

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

    let api = async |path, form: &[(&str, &str)]| {
        let response = server.post_form(path, "application/json", form).await;
        (response.status(), response.text().await.unwrap())
    };
    let (_, tags) = api("/api/tags", &[]).await;
    assert_eq!(tags, r#"{"rust":1,"web":1}"#);
    let (_, posts) = api("/api/posts", &[("tags[0]", "rust")]).await;
    assert!(posts.contains("Live Post"), "{posts}");
    assert!(!posts.contains("Secret Draft"), "{posts}");
    assert!(!posts.contains("Other Topic"), "{posts}");
    let names: Vec<_> = (0..21).map(|i| format!("tags[{i}]")).collect();
    let many: Vec<_> = names.iter().map(|name| (name.as_str(), "a")).collect();
    let (status, _) = api("/api/posts", &many).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// The limit needs the visitor's address, which only a real connection has.
#[tokio::test]
async fn one_visitors_limit_is_not_anothers() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    for _ in 0..101 {
        server.get("/no-such-page").await;
    }
    let same = server.get("/colophon").await;
    assert_eq!(same.status(), StatusCode::TOO_MANY_REQUESTS);
    let request = server.client.get(format!("{}/colophon", server.url));
    let other = request
        .header("x-forwarded-for", "203.0.113.7")
        .send()
        .await;
    assert_eq!(other.unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn every_kind_of_database_login_works() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "DEFINE USER ns ON NAMESPACE PASSWORD 'ns-password' ROLES EDITOR;
             DEFINE USER db ON DATABASE PASSWORD 'db-password' ROLES EDITOR;"
                .to_string(),
        )
        .await;
    for login in [
        [
            ("SURREAL_NAMESPACE_USER", "ns"),
            ("SURREAL_NAMESPACE_PASS", "ns-password"),
        ],
        [
            ("SURREAL_USERNAME", "db"),
            ("SURREAL_PASSWORD", "db-password"),
        ],
        [("SURREAL_USER", "db"), ("SURREAL_PASS", "db-password")],
    ] {
        let mut settings = vec![("SURREAL_ROOT_USER", ""), ("SURREAL_ROOT_PASS", "")];
        settings.extend(login);
        let (mut site, url) = start_server(&server.database_url, &settings);
        wait_until_ok(&server.client, &format!("{url}/ready"), &mut site).await;
        let feed = server.client.get(format!("{url}/rss.xml")).send().await;
        assert_eq!(feed.unwrap().status(), StatusCode::OK, "{login:?}");
    }
}

#[tokio::test]
async fn production_does_not_start_without_a_login() {
    let settings = [
        ("RUST_ENV", "production"),
        ("SURREAL_ROOT_USER", ""),
        ("SURREAL_ROOT_PASS", ""),
        ("SURREAL_NAMESPACE_USER", ""),
        ("SURREAL_NAMESPACE_PASS", ""),
        ("SURREAL_USERNAME", ""),
        ("SURREAL_PASSWORD", ""),
        ("SURREAL_USER", ""),
        ("SURREAL_PASS", ""),
        ("SURREAL_ALLOW_ANONYMOUS", ""),
    ];
    let (mut server, _) = start_server("http://127.0.0.1:9", &settings);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = server.0.try_wait().expect("process status") {
            break status;
        }
        assert!(Instant::now() < deadline, "the server keeps running");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(!status.success());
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

/// Topics can contain anything, and links to them must lead to their posts.
#[tokio::test]
async fn links_to_topics_lead_to_their_posts() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             CREATE post SET title = 'Dots and pluses', summary = 'S', body = 'B',
                 tags = ['node.js', 'c++', 'a&b'], author = author:ada, is_published = true;"
                .to_string(),
        )
        .await;
    let post = server.content("/post/dots-and-pluses").await;
    let links: Vec<_> = post
        .split("href=\"")
        .filter_map(|rest| rest.split('"').next())
        .filter(|link| link.starts_with("/archive?tag="))
        .collect();
    assert_eq!(links.len(), 3, "{links:?}");
    for link in links {
        let archive = server.content(&link.replace("&amp;", "&")).await;
        assert!(archive.contains("/post/dots-and-pluses"), "{link}");
    }
}

/// The router in the browser has no route for these, so without this attribute
/// a click would show "not found".
#[tokio::test]
async fn links_to_files_leave_the_app() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             CREATE post SET title = 'Post', summary = 'S', body = 'B', tags = [],
                 author = author:ada, is_published = true;"
                .to_string(),
        )
        .await;
    for (path, targets) in [
        ("/post/post", vec!["/post/post/raw.md"]),
        ("/about", vec!["/feed/rss.xml", "/feed/feed.xml"]),
    ] {
        let page = server.page(path).await;
        let body = page.split_once("<body").expect("a body").1;
        for target in targets {
            let links: Vec<_> = body
                .split("<a ")
                .skip(1)
                .filter_map(|rest| rest.split('>').next())
                .filter(|attributes| attributes.contains(&format!("href=\"{target}\"")))
                .collect();
            assert!(!links.is_empty(), "{path} links {target}");
            for link in links {
                assert!(link.contains("rel=\"external\""), "{path}: {link}");
            }
        }
    }
}

#[tokio::test]
async fn projects_and_notes_show_synced_activity() {
    let Some(server) = TestServer::start().await else {
        return;
    };
    server
        .sql(
            "CREATE reference SET title = 'Engine', description = 'Runs on steam', tags = [],
                 url = 'https://github.com/Ada/Engine', is_published = true,
                 tech_stack = ['Rust', 'C'], teck_stack_percentage = [90, 10];
             CREATE reference SET title = 'Hidden project', description = 'D', tags = [],
                 url = 'https://example.com', tech_stack = [], teck_stack_percentage = [];
             CREATE activity:`github-1` SET content = 'Released ada/engine: v1', tags = [],
                 source = 'https://github.com/ada/engine/releases/tag/v1';"
                .to_string(),
        )
        .await;
    let projects = server.content("/references").await;
    for text in [
        "Engine",
        "Rust 90%, C 10%",
        "Latest activity",
        "Released ada/engine: v1",
    ] {
        assert!(projects.contains(text), "{text}: {projects}");
    }
    assert!(!projects.contains("Hidden project"));

    let notes = server.content("/notes").await;
    assert!(notes.contains("Released ada/engine: v1"), "{notes}");
    assert!(notes.contains(">GitHub</p>"), "{notes}");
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

    let post = server.content("/post/tracing-a-request").await;
    let more = post.split("More about").nth(1).expect("a list of others");
    assert!(more.contains(r#"href="/post/quorum-reads""#), "{more}");
    assert!(
        !more.contains(r#"href="/post/tracing-a-request""#),
        "{more}"
    );

    // Without the hidden field, programs would not give themselves away.
    let form = server.content("/contact").await;
    assert!(form.contains(r#"name="data[website]""#), "{form}");

    // A filled honeypot is answered like a sent message, and nothing is sent.
    let message = [
        ("data[name]", "Bot"),
        ("data[email]", "bot@example.com"),
        ("data[subject]", "Hi"),
        ("data[message]", "Hi"),
        ("data[website]", "https://example.com"),
    ];
    let response = server
        .post_form("/api/contact", "text/html", &message)
        .await;
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(header(&response, "location"), "/contact?sent=true");
    let sent = server.page("/contact?sent=true").await;
    assert!(sent.contains("Message sent."));

    // A mistake is explained on the page itself, or by a status to programs.
    let mut mistake = message;
    mistake[1].1 = "nobody";
    mistake[4].1 = "";
    let referred = server
        .client
        .post(format!("{}/api/contact", server.url))
        .header("Accept", "text/html")
        .header("Referer", format!("{}/contact", server.url))
        .form(&mistake)
        .send()
        .await
        .unwrap();
    assert_eq!(referred.status(), StatusCode::FOUND);
    let back = header(&referred, "location");
    let path = back.strip_prefix(&server.url).unwrap_or(back);
    assert!(path.starts_with("/contact?"), "{back}");
    let page = server.page(path).await;
    assert!(page.contains("doesn't look right"), "{page}");
    let refused = server
        .post_form("/api/contact", "application/json", &mistake)
        .await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);

    // Nothing is set up to send mail here, and the sender must learn that.
    let mut unsent = message;
    unsent[4].1 = "";
    let failed = server
        .post_form("/api/contact", "application/json", &unsent)
        .await;
    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!failed.text().await.unwrap().contains("SMTP"));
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
    assert_eq!(failed.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "an outage must fail, not hang"
    );
    // Search engines drop pages that are "not found".
    let (post, home, health) = tokio::join!(
        server.get("/post/anything"),
        server.get("/"),
        server.get("/health")
    );
    assert_eq!(post.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(home.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(health.status(), StatusCode::OK, "the process is fine");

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
async fn is_alive_but_not_ready_without_a_database() {
    // Nothing listens on this port.
    let (mut server, url) = start_server(&format!("http://127.0.0.1:{}", free_port()), &[]);
    let client = Client::new();
    wait_until_ok(&client, &format!("{url}/health"), &mut server).await;
    for path in ["/ready", "/", "/sitemap.xml"] {
        let response = client.get(format!("{url}{path}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert!(!header(&response, "retry-after").is_empty(), "{path}");
    }
}

#[tokio::test]
async fn activities_require_the_api_key_and_paginate_newest_first() {
    let Some(server) = TestServer::start().await else {
        return;
    };

    assert!(server.activities(0).await.is_empty());
    for key in ["", "wrong"] {
        assert_eq!(
            server.create_activity(key, "rejected", &[]).await,
            StatusCode::FORBIDDEN,
            "key {key:?}"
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
        assert!(
            std::env::var_os("REQUIRE_SITE_BUILD").is_none(),
            "target/site/pkg is missing"
        );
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
