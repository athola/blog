use std::time::Duration;

use tokio_retry::{strategy::ExponentialBackoff, RetryIf};
use tracing::{error, warn};

/// Configuration for retry behavior when invoking asynchronous operations.
#[derive(Debug, Clone, Copy)]
pub struct RetryConfig {
    /// The delay in milliseconds before the first retry. It doubles each time.
    pub initial_delay_millis: u64,
    /// The maximum delay in seconds between retry attempts.
    pub max_delay_secs: u64,
    /// The maximum number of retry attempts.
    pub max_retries: u32,
}

impl RetryConfig {
    /// Creates a new `RetryConfig` with specified delay and retry parameters.
    #[must_use]
    pub fn new(initial_delay_millis: u64, max_delay_secs: u64, max_retries: u32) -> Self {
        Self {
            initial_delay_millis,
            max_delay_secs,
            max_retries,
        }
    }

    fn strategy(&self) -> impl Iterator<Item = Duration> + Clone {
        // `from_millis` takes the base of a power, not a delay.
        ExponentialBackoff::from_millis(2)
            .factor(self.initial_delay_millis / 2)
            .max_delay(Duration::from_secs(self.max_delay_secs))
            .take(self.max_retries as usize)
    }
}

impl Default for RetryConfig {
    /// Returns a default `RetryConfig` with `initial_delay_millis` of 50ms,
    /// `max_delay_secs` of 2s, and `max_retries` of 3.
    fn default() -> Self {
        Self {
            initial_delay_millis: 50,
            max_delay_secs: 2,
            max_retries: 3,
        }
    }
}

/// Runs `operation`, and runs it again after each failure that `is_temporary`
/// accepts, for as long as `config` allows.
///
/// `context` names the operation in the log.
///
/// # Errors
///
/// Returns the last error of `operation`.
pub async fn retry_async<F, Fut, T, E>(
    context: &str,
    config: RetryConfig,
    is_temporary: impl Fn(&E) -> bool,
    operation: F,
) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    E: std::fmt::Debug,
{
    let should_retry = |err: &E| {
        let retry = is_temporary(err);
        if retry {
            warn!(error = ?err, context, "Operation failed");
        }
        retry
    };
    let result = RetryIf::spawn(config.strategy(), operation, should_retry).await;
    if let Err(err) = &result {
        error!(error = ?err, context, "Operation failed, giving up");
    }
    result
}

/// Returns `true` if `email` is structurally valid: a single `@`, a 1-64 byte
/// local part, a dotted domain whose final label (TLD) is at least two
/// characters, and only standard email characters throughout.
#[must_use]
pub fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.is_empty() || trimmed.len() > 254 {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('@').collect();
    if parts.len() != 2 {
        return false;
    }
    let (local, domain) = (parts[0], parts[1]);
    if local.is_empty() || local.len() > 64 {
        return false;
    }
    if domain.is_empty() || !domain.contains('.') {
        return false;
    }
    let domain_parts: Vec<&str> = domain.split('.').collect();
    if domain_parts.iter().any(|p| p.is_empty()) {
        return false;
    }
    match domain_parts.last() {
        Some(tld) if tld.len() >= 2 => {}
        _ => return false,
    }
    let valid_local = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c));
    let valid_domain = domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    valid_local && valid_domain
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The result, and how often the operation ran. It fails `failures` times.
    fn run(failures: u32, is_temporary: bool) -> (Result<&'static str, &'static str>, u32) {
        let attempts = Cell::new(0);
        let config = RetryConfig::new(2, 1, 3);
        let result = tokio_test::block_on(retry_async(
            "test",
            config,
            |_| is_temporary,
            || {
                attempts.set(attempts.get() + 1);
                let failed = attempts.get() <= failures;
                async move {
                    if failed {
                        Err("no")
                    } else {
                        Ok("yes")
                    }
                }
            },
        ));
        (result, attempts.get())
    }

    #[test]
    fn retries_temporary_failures_a_limited_number_of_times() {
        assert_eq!(run(0, true), (Ok("yes"), 1));
        assert_eq!(run(2, true), (Ok("yes"), 3));
        assert_eq!(run(9, true), (Err("no"), 4));
    }

    #[test]
    fn does_not_retry_permanent_failures() {
        assert_eq!(run(2, false), (Err("no"), 1));
    }

    #[test]
    fn delays_double_up_to_the_longest() {
        let delays = |config: RetryConfig| -> Vec<u128> {
            config.strategy().map(|delay| delay.as_millis()).collect()
        };
        assert_eq!(delays(RetryConfig::default()), [50, 100, 200]);
        assert_eq!(delays(RetryConfig::new(400, 1, 4)), [400, 800, 1000, 1000]);
    }

    #[test]
    fn is_valid_email_accepts_valid_addresses() {
        assert!(is_valid_email("user@example.com"));
        assert!(is_valid_email("user+tag@sub.example.com"));
        assert!(is_valid_email("user.name@example.co.uk"));
        assert!(is_valid_email("  User@Example.COM  ")); // trimmed
    }

    #[test]
    fn is_valid_email_rejects_invalid_addresses() {
        assert!(!is_valid_email(""));
        assert!(!is_valid_email("invalid")); // no @
        assert!(!is_valid_email("user@@example.com")); // multiple @
        assert!(!is_valid_email("user@")); // no domain
        assert!(!is_valid_email("@example.com")); // no local part
        assert!(!is_valid_email("user@domain")); // no TLD
        assert!(!is_valid_email("user@example.c")); // single-char TLD
        assert!(!is_valid_email("user@.com")); // empty domain part
        assert!(!is_valid_email("user<script>@example.com")); // bad chars
    }
}
