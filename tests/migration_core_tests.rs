//! Runs the files in `migrations/` against an in-memory SurrealDB and checks
//! the behavior they define: constraints, defaults, indexes and events.
#![allow(clippy::result_large_err)]

use surrealdb::engine::local::{Db, Mem};
use surrealdb::types::SurrealValue;
use surrealdb::{IndexedResults, Surreal};

#[derive(Debug, PartialEq, SurrealValue)]
struct ActivityRow {
    content: String,
    tags: Vec<String>,
    source: Option<String>,
}

/// Contents of every migration, in the order they are applied.
fn migrations() -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir("migrations")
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

async fn empty_db() -> Surreal<Db> {
    let db = Surreal::new::<Mem>(()).await.expect("in-memory database");
    db.use_ns("test").use_db("test").await.expect("namespace");
    db
}

/// Runs a query and fails the test if any statement in it errors.
async fn run(db: &Surreal<Db>, query: impl Into<String>) -> IndexedResults {
    let query = query.into();
    db.query(query.clone())
        .await
        .and_then(IndexedResults::check)
        .unwrap_or_else(|e| panic!("query failed: {e}\n{query}"))
}

async fn is_rejected(db: &Surreal<Db>, query: &str) -> bool {
    db.query(query.to_string())
        .await
        .and_then(IndexedResults::check)
        .is_err()
}

/// A fully migrated database holding one author, `author:ada`.
async fn migrated_db() -> Surreal<Db> {
    let db = empty_db().await;
    for migration in migrations() {
        run(&db, migration).await;
    }
    run(
        &db,
        "CREATE author:ada SET name = 'Ada', email = 'ada@example.com'",
    )
    .await;
    db
}

/// `CREATE` statement for a post by `author:ada`, with `extra` assignments.
fn create_post(id: &str, title: &str, extra: &str) -> String {
    format!(
        "CREATE post:{id} SET title = '{title}', summary = 'Summary', body = 'Body', \
         tags = ['test'], author = author:ada {extra}"
    )
}

async fn activities(db: &Surreal<Db>) -> Vec<ActivityRow> {
    run(
        db,
        "SELECT content, tags, source, created_at FROM activity ORDER BY created_at ASC",
    )
    .await
    .take(0)
    .expect("activity rows")
}

async fn int(db: &Surreal<Db>, query: &str) -> Option<i64> {
    run(db, query).await.take(0).expect("integer value")
}

async fn string(db: &Surreal<Db>, query: &str) -> Option<String> {
    run(db, query).await.take(0).expect("string value")
}

mod migration_core_tests {
    use super::*;

    #[tokio::test]
    async fn migrations_can_be_reapplied() {
        let db = migrated_db().await;
        for migration in migrations() {
            run(&db, migration).await;
        }
        assert_eq!(
            string(&db, "SELECT VALUE name FROM author:ada").await,
            Some("Ada".to_string())
        );
    }

    #[tokio::test]
    async fn later_migrations_preserve_existing_posts() {
        let db = empty_db().await;
        let migrations = migrations();
        run(&db, migrations[0].clone()).await;
        run(
            &db,
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com'",
        )
        .await;
        run(&db, create_post("old", "Old Post", "")).await;

        for migration in &migrations[1..] {
            run(&db, migration.clone()).await;
        }

        assert_eq!(
            string(&db, "SELECT VALUE title FROM post:old").await,
            Some("Old Post".to_string())
        );
        // Posts written before a field existed must stay editable.
        run(&db, "UPDATE post:old SET total_views = 7").await;
        assert_eq!(
            int(&db, "SELECT VALUE total_views FROM post:old").await,
            Some(7)
        );
    }

    #[tokio::test]
    async fn constraints_reject_invalid_rows() {
        let db = migrated_db().await;
        run(&db, create_post("first", "First", "")).await;

        let comment = |content: &str, email: &str| {
            format!(
                "CREATE comment SET content = '{content}', author_name = 'Bob', \
                 author_email = '{email}', post_id = post:first"
            )
        };
        assert!(!is_rejected(&db, &comment("hi", "bob+tag@example.co.uk")).await);

        for (reason, query) in [
            (
                "author email is malformed",
                "CREATE author SET name = 'Bad', email = 'not-an-email'".to_string(),
            ),
            (
                "author name is missing",
                "CREATE author SET email = 'x@example.com'".to_string(),
            ),
            (
                "author email is taken",
                "CREATE author SET name = 'Copy', email = 'ada@example.com'".to_string(),
            ),
            (
                "post has no author",
                "CREATE post SET title = 'T', summary = 'S', body = 'B', tags = []".to_string(),
            ),
            (
                "post slug is taken",
                create_post("second", "Other", ", slug = 'first'"),
            ),
            ("comment email is malformed", comment("hi", "nope")),
            (
                "comment is too long",
                comment(&"x".repeat(2001), "bob@example.com"),
            ),
        ] {
            assert!(is_rejected(&db, &query).await, "should reject: {reason}");
        }
    }

    #[tokio::test]
    async fn posts_get_defaults_slug_and_read_time() {
        let db = migrated_db().await;
        run(&db, create_post("short", "Hello, Big World!", "")).await;
        let long_body = "word ".repeat(650);
        run(
            &db,
            create_post("long", "Long Read", &format!(", body = '{long_body}'")),
        )
        .await;

        assert_eq!(
            string(&db, "SELECT VALUE slug FROM post:short").await,
            Some("hello-big-world".to_string())
        );
        for (query, expected) in [
            ("SELECT VALUE total_views FROM post:short", 0),
            ("SELECT VALUE comment_count FROM post:short", 0),
            ("SELECT VALUE read_time FROM post:short", 1),
            ("SELECT VALUE read_time FROM post:long", 3),
        ] {
            assert_eq!(int(&db, query).await, Some(expected), "{query}");
        }
        assert!(
            activities(&db).await.is_empty(),
            "drafts must not be announced"
        );
    }

    #[tokio::test]
    async fn comment_count_tracks_approved_comments() {
        let db = migrated_db().await;
        run(&db, create_post("p", "Post", "")).await;
        for (id, approved) in [("one", true), ("two", true), ("pending", false)] {
            run(
                &db,
                format!(
                    "CREATE comment:{id} SET content = 'c', author_name = 'Bob', \
                     author_email = 'bob@example.com', post_id = post:p, is_approved = {approved}"
                ),
            )
            .await;
        }
        let count = "SELECT VALUE comment_count FROM post:p";
        assert_eq!(int(&db, count).await, Some(2));

        run(&db, "DELETE comment:one").await;
        assert_eq!(int(&db, count).await, Some(1));
    }

    #[tokio::test]
    async fn publishing_a_post_announces_it_once() {
        let db = migrated_db().await;
        run(&db, create_post("draft", "Draft Post", "")).await;
        run(&db, "UPDATE post:draft SET is_published = true").await;
        run(&db, "UPDATE post:draft SET total_views = 1").await;
        run(
            &db,
            create_post(
                "direct",
                "Direct Post",
                ", is_published = true, slug = 'my-post-case-post'",
            ),
        )
        .await;

        let expected = |title: &str, slug: &str| {
            let url = format!("https://alexthola.com/post/{slug}");
            ActivityRow {
                content: format!("Published on Alex Thola's blog: {title} - Summary ({url})"),
                tags: vec!["new post".to_string(), "blog".to_string()],
                source: Some(url),
            }
        };
        assert_eq!(
            activities(&db).await,
            [
                expected("Draft Post", "draft-post"),
                expected("Direct Post", "my-post-case-post"),
            ]
        );
    }

    #[tokio::test]
    async fn announcement_derives_missing_slug_and_truncates_summary() {
        let db = migrated_db().await;
        let summary = "A".repeat(220);
        run(
            &db,
            create_post(
                "p",
                "Slugless Title",
                &format!(", summary = '{summary}', is_published = true"),
            ),
        )
        .await;

        let rows = activities(&db).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].content,
            format!(
                "Published on Alex Thola's blog: Slugless Title - {}... \
                 (https://alexthola.com/post/slugless-title)",
                "A".repeat(180)
            )
        );
    }
}
