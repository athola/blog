//! How the application talks to SurrealDB.

use core::fmt::Debug;
use core::future::Future;
use core::time::Duration;

use shared_utils::{RetryConfig, retry_async};

/// The connection to SurrealDB.
///
/// This is a WebSocket on purpose. The HTTP client sends the token it got at
/// sign-in with every query and never renews it, so it stops working when the
/// token expires, an hour later by default. A WebSocket stays signed in, and
/// signs in again by itself after a lost connection.
pub type Client = surrealdb::engine::remote::ws::Client;

/// Longest a page waits for one query, retries included. While the connection
/// is down, queries wait for it to return and would otherwise never finish.
pub const QUERY_DEADLINE: Duration = Duration::from_secs(10);

/// Runs a query with the default retries, and gives up after [`QUERY_DEADLINE`].
///
/// `context` names the query in the log.
///
/// # Errors
///
/// Returns the last error of `operation`, or an error saying that it timed out.
pub async fn query_with_retry<F, Fut, T, E>(context: &str, operation: F) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
    E: Debug + From<surrealdb::Error>,
{
    let query = retry_async(context, RetryConfig::default(), operation);
    within_deadline(context, QUERY_DEADLINE, query).await
}

/// Runs database work, and gives up after `limit`.
///
/// # Errors
///
/// Returns the error of `work`, or an error saying that `context` timed out.
pub async fn within_deadline<T, E>(
    context: &str,
    limit: Duration,
    work: impl Future<Output = Result<T, E>>,
) -> Result<T, E>
where
    E: From<surrealdb::Error>,
{
    match tokio::time::timeout(limit, work).await {
        Ok(result) => result,
        Err(_) => {
            tracing::error!(context, "Database work timed out");
            Err(surrealdb::Error::internal(format!("{context} timed out")).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn gives_up_on_a_query_that_never_finishes() {
        let result: Result<(), surrealdb::Error> =
            query_with_retry("stuck", core::future::pending).await;
        assert!(result.unwrap_err().to_string().contains("stuck timed out"));
    }
}
