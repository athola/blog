//! How the application talks to SurrealDB.

use core::future::Future;
use core::time::Duration;
use std::sync::{Arc, PoisonError, RwLock};

use shared_utils::{RetryConfig, retry_async};
use surrealdb::types::QueryError;
use surrealdb::{Connection, Surreal};

use crate::types::{ActivityRow, Post};

/// The connection to SurrealDB.
///
/// This is a WebSocket on purpose. The HTTP client sends the token it got at
/// sign-in with every query and never renews it, so it stops working when the
/// token expires, an hour later by default. A WebSocket stays signed in, and
/// signs in again by itself after a lost connection.
pub type Client = surrealdb::engine::remote::ws::Client;

/// Boxed because it is large, and most queries succeed.
pub type Error = Box<surrealdb::Error>;

/// Longest a page waits for one query, retries included. While the connection
/// is down, queries wait for it to return and would otherwise never finish.
pub const QUERY_DEADLINE: Duration = Duration::from_secs(10);

/// The connection in use, which can be replaced when it stops working. Clones
/// share it.
#[derive(Clone, Debug)]
pub struct Database(Arc<RwLock<Arc<Surreal<Client>>>>);

impl Database {
    #[must_use]
    pub fn new(connection: Surreal<Client>) -> Self {
        Self(Arc::new(RwLock::new(Arc::new(connection))))
    }

    /// Ask for this each time. Someone who keeps it misses a replacement.
    #[must_use]
    pub fn current(&self) -> Arc<Surreal<Client>> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn replace(&self, connection: Surreal<Client>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(connection);
    }
}

/// Whether the same query may succeed a moment later. The other errors are
/// about the query or the data, and would only make a visitor wait.
#[must_use]
pub fn is_temporary(error: &Error) -> bool {
    if let Some(QueryError::TransactionConflict) = error.query_details() {
        return true;
    }
    !(error.is_query()
        || error.is_validation()
        || error.is_configuration()
        || error.is_serialization()
        || error.is_not_allowed()
        || error.is_not_found()
        || error.is_already_exists()
        || error.is_thrown())
}

/// Runs a query, again if it fails for a reason that may pass, and gives up
/// after [`QUERY_DEADLINE`]. `context` names the query in the log.
///
/// # Errors
///
/// Returns the last error of `operation`, or an error saying that it timed out.
/// It is in the log already.
pub async fn query_with_retry<F, Fut, T>(context: &str, operation: F) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    let query = retry_async(context, RetryConfig::default(), is_temporary, operation);
    within_deadline(context, QUERY_DEADLINE, query).await
}

/// Runs database work, and gives up after `limit`.
///
/// # Errors
///
/// Returns the error of `work`, or an error saying that `context` timed out.
pub async fn within_deadline<T>(
    context: &str,
    limit: Duration,
    work: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    match tokio::time::timeout(limit, work).await {
        Ok(result) => result,
        Err(_) => {
            tracing::error!(context, "Database work timed out");
            Err(surrealdb::Error::internal(format!("{context} timed out")).into())
        }
    }
}

/// Published posts, newest first: those with at least one of `tags`, or all if
/// there are none. At most `limit`, if given.
///
/// Whatever shows posts in full reads them here, so that drafts are left out in
/// one place.
///
/// # Errors
///
/// Fails if the database does.
pub async fn published_posts<C: Connection>(
    db: &Surreal<C>,
    tags: &[String],
    limit: Option<usize>,
) -> Result<Vec<Post>, Error> {
    let with_tags = if tags.is_empty() {
        ""
    } else {
        "AND tags CONTAINSANY $tags"
    };
    let limit = limit.map_or_else(String::new, |limit| format!("LIMIT {limit}"));
    let query = format!(
        "SELECT title, summary, body, tags, slug, read_time ?? 0 AS read_time, created_at,
            updated_at, header_image, {{ name: author.name ?? '' }} AS author
         FROM post WHERE is_published = true AND slug != NONE {with_tags}
         ORDER BY created_at DESC {limit}"
    );
    query_with_retry("published_posts", || async {
        let mut result = db.query(&query).bind(("tags", tags.to_vec())).await?;
        Ok(result.take(0)?)
    })
    .await
}

/// Saves activities. Any that already exist stay as they are, so trying again
/// does no harm.
///
/// # Errors
///
/// Fails if the database does. It may still save them later, when the
/// connection returns.
pub async fn save_activities<C: Connection>(
    db: &Surreal<C>,
    rows: Vec<ActivityRow>,
) -> Result<(), Error> {
    query_with_retry("save_activities", || async {
        // Not INSERT IGNORE, which also hides rows that the table refuses.
        let query = "INSERT INTO activity $rows
             ON DUPLICATE KEY UPDATE content = content RETURN NONE";
        db.query(query)
            .bind(("rows", rows.clone()))
            .await?
            .check()?;
        Ok(())
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use surrealdb::engine::any::Any;

    /// An in-memory database with the site's tables.
    pub(crate) async fn database() -> Surreal<Any> {
        let db: Surreal<Any> = Surreal::init();
        db.connect("memory").await.unwrap();
        db.use_ns("test").use_db("test").await.unwrap();
        for migration in [
            include_str!("../../migrations/0001_initial_schema.surql"),
            include_str!("../../migrations/0004_add_activity_table.surql"),
        ] {
            db.query(migration).await.unwrap().check().unwrap();
        }
        db
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_on_a_query_that_never_finishes() {
        let result: Result<(), Error> = query_with_retry("stuck", core::future::pending).await;
        assert!(result.unwrap_err().to_string().contains("stuck timed out"));
    }

    #[test]
    fn only_errors_that_may_pass_are_temporary() {
        let temporary = |error: surrealdb::Error| is_temporary(&error.into());
        let text = || "text".to_string();
        assert!(temporary(surrealdb::Error::connection(text(), None)));
        assert!(temporary(surrealdb::Error::internal(text())));
        assert!(temporary(surrealdb::Error::query(
            text(),
            QueryError::TransactionConflict
        )));
        assert!(!temporary(surrealdb::Error::query(text(), None)));
        assert!(!temporary(surrealdb::Error::not_allowed(text(), None)));
        assert!(!temporary(surrealdb::Error::thrown(text())));
    }

    #[tokio::test]
    async fn a_missing_table_is_not_asked_for_again() {
        let db: Surreal<Any> = Surreal::init();
        db.connect("memory").await.unwrap();
        db.use_ns("test").use_db("test").await.unwrap();
        let error = published_posts(&db, &[], None).await.unwrap_err();
        assert!(!is_temporary(&error), "{error:?}");
    }

    #[tokio::test]
    async fn published_posts_leaves_out_drafts_and_allows_gaps() {
        let db = database().await;
        db.query(
            "CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
             LET $post = { summary: 'S', body: 'B', author: author:ada, is_published: true };
             CREATE post CONTENT $post + { title: 'Old', tags: ['rust'],
                 created_at: d'2025-01-01T00:00:00Z' };
             CREATE post CONTENT $post + { title: 'New', tags: ['c++', 'web'],
                 created_at: d'2026-01-01T00:00:00Z', author: author:gone };
             CREATE post CONTENT $post + { title: '???', tags: ['rust'] };
             CREATE post CONTENT $post + { title: 'Draft', tags: ['rust'], is_published: false };
             UPDATE post SET read_time = NONE WHERE title = 'Old';",
        )
        .await
        .unwrap()
        .check()
        .unwrap();
        let titles = async |tags: &[&str], limit| -> Vec<String> {
            let tags: Vec<String> = tags.iter().map(ToString::to_string).collect();
            let posts = published_posts(&db, &tags, limit).await.unwrap();
            posts.into_iter().map(|post| post.title).collect()
        };
        assert_eq!(titles(&[], None).await, ["New", "Old"]);
        assert_eq!(titles(&[], Some(1)).await, ["New"]);
        assert_eq!(titles(&["rust"], None).await, ["Old"]);
        assert_eq!(titles(&["c++", "rust"], None).await, ["New", "Old"]);

        let posts = published_posts(&db, &[], None).await.unwrap();
        assert_eq!(posts[0].author.name, "", "a deleted author has no name");
        assert_eq!(posts[1].author.name, "Ada");
        assert_eq!(posts[1].slug, "old");
        assert_eq!(posts[1].read_time, 0);
    }
}
