//! Exponential backoff retry helper with bounded jitter.

use std::future::Future;
use std::time::Duration;

use rand::Rng;

use crate::error::AppError;

/// Classifies an operation failure as retryable or terminal.
#[derive(Debug)]
pub enum RetryError {
    Retryable(AppError),
    Terminal(AppError),
}

/// Executes `op` up to `1 + max_retries` times on retryable errors.
pub async fn execute_with_retry<T, F, Fut>(max_retries: u32, mut op: F) -> Result<T, AppError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RetryError>>,
{
    let mut attempt: u32 = 0;
    loop {
        match op().await {
            Ok(val) => return Ok(val),
            Err(RetryError::Terminal(err)) => return Err(err),
            Err(RetryError::Retryable(err)) => {
                if attempt >= max_retries {
                    return Err(err);
                }
                let backoff_ms = 75_u64.saturating_mul(1_u64 << attempt.min(5));
                let jitter_ms = rand::thread_rng().gen_range(0_u64..=35_u64);
                tokio::time::sleep(Duration::from_millis(backoff_ms + jitter_ms)).await;
                attempt = attempt.saturating_add(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use super::*;

    #[tokio::test]
    async fn retries_transient_errors_until_success() {
        let attempts = Arc::new(AtomicU32::new(0));
        let attempts_ref = Arc::clone(&attempts);

        let result = execute_with_retry(2, move || {
            let counter = Arc::clone(&attempts_ref);
            async move {
                let n = counter.fetch_add(1, Ordering::SeqCst);
                if n < 2 {
                    Err(RetryError::Retryable(AppError::UpstreamFailure {
                        provider: "test".into(),
                        status: Some(503),
                        message: "transient".into(),
                    }))
                } else {
                    Ok("ok")
                }
            }
        })
        .await;

        assert_eq!(result.expect("should succeed on 3rd attempt"), "ok");
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn does_not_retry_terminal_errors() {
        let attempts = Arc::new(AtomicU32::new(0));
        let attempts_ref = Arc::clone(&attempts);

        let result: Result<(), AppError> = execute_with_retry(3, move || {
            let counter = Arc::clone(&attempts_ref);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                Err(RetryError::Terminal(AppError::BadRequest("invalid".into())))
            }
        })
        .await;

        assert!(matches!(result, Err(AppError::BadRequest(_))));
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
    }
}
