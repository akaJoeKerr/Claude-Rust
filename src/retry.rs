//! Error recovery and retry mechanism

use anyhow::Result;
use std::time::Duration;
use tokio::time::sleep;
use tracing::{debug, info, warn};

/// Retry configuration
#[derive(Debug, Clone, Copy)]
pub struct RetryConfig {
    pub max_attempts: u32,
    pub initial_delay_ms: u64,
    pub max_delay_ms: u64,
    pub backoff_multiplier: f32,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_delay_ms: 1000,
            max_delay_ms: 10000,
            backoff_multiplier: 2.0,
        }
    }
}

impl RetryConfig {
    pub fn new(max_attempts: u32) -> Self {
        Self {
            max_attempts,
            ..Default::default()
        }
    }

    pub fn with_delay(mut self, initial_ms: u64, max_ms: u64) -> Self {
        self.initial_delay_ms = initial_ms;
        self.max_delay_ms = max_ms;
        self
    }

    pub fn exponential_backoff() -> Self {
        Self {
            max_attempts: 3,
            initial_delay_ms: 500,
            max_delay_ms: 8000,
            backoff_multiplier: 2.5,
        }
    }

    fn get_delay(&self, attempt: u32) -> Duration {
        let delay_ms = (self.initial_delay_ms as f32
            * self.backoff_multiplier.powi(attempt as i32 - 1))
            .min(self.max_delay_ms as f32) as u64;

        Duration::from_millis(delay_ms)
    }
}

/// Retry outcome
#[derive(Debug, Clone)]
pub enum RetryOutcome<T, E> {
    Success { result: T, attempts: u32 },
    Failure { error: E, attempts: u32 },
    Exhausted { last_error: E, attempts: u32 },
}

/// Retry options
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryPredicate {
    /// Never retry
    Never,
    /// Always retry
    Always,
    /// Retry only on specific error messages
    OnMessage(&'static str),
    /// Retry only if error message contains substring
    OnContains(&'static str),
    /// Retry transient errors (network, timeout, etc.)
    Transient,
}

impl RetryPredicate {
    fn should_retry(&self, error: &str) -> bool {
        match self {
            RetryPredicate::Never => false,
            RetryPredicate::Always => true,
            RetryPredicate::OnMessage(msg) => error.contains(msg),
            RetryPredicate::OnContains(substr) => error.contains(substr),
            RetryPredicate::Transient => {
                // Common transient error patterns
                let lower = error.to_lowercase();
                lower.contains("timeout")
                    || lower.contains("connection")
                    || lower.contains("network")
                    || lower.contains("temporary")
                    || lower.contains("rate limit")
                    || lower.contains("503")
                    || lower.contains("502")
                    || lower.contains("429")
            }
        }
    }
}

/// Retry utility
pub struct Retry {
    config: RetryConfig,
}

impl Retry {
    pub fn new(config: RetryConfig) -> Self {
        Self { config }
    }

    pub fn with_config(mut self, config: RetryConfig) -> Self {
        self.config = config;
        self
    }

    /// Execute an async function with retry logic
    pub async fn execute<F, T, E, Fut>(
        &self,
        operation: F,
        predicate: RetryPredicate,
    ) -> RetryOutcome<T, E>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T, E>>,
        E: std::fmt::Display,
    {
        for attempt in 1..=self.config.max_attempts {
            match operation().await {
                Ok(result) => {
                    if attempt > 1 {
                        info!("Operation succeeded on attempt {}", attempt);
                    }
                    return RetryOutcome::Success {
                        result,
                        attempts: attempt,
                    };
                }
                Err(error) => {
                    let error_msg = error.to_string();
                    debug!("Attempt {} failed: {}", attempt, error_msg);

                    // Check if we should retry
                    if attempt < self.config.max_attempts && predicate.should_retry(&error_msg) {
                        let delay = self.config.get_delay(attempt);
                        warn!(
                            "Attempt {} failed, retrying in {:?}: {}",
                            attempt, delay, error_msg
                        );
                        sleep(delay).await;
                        continue;
                    }

                    if attempt == self.config.max_attempts {
                        warn!(
                            "Operation failed after {} attempts: {}",
                            self.config.max_attempts, error_msg
                        );
                        return RetryOutcome::Exhausted {
                            last_error: error,
                            attempts: attempt,
                        };
                    }

                    return RetryOutcome::Failure {
                        error,
                        attempts: attempt,
                    };
                }
            }

            unreachable!()
        }

        panic!("Retry loop exited unexpectedly")
    }

    /// Execute operation with exponential backoff for transient errors
    pub async fn execute_transient<F, T, E, Fut>(&self, operation: F) -> RetryOutcome<T, E>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T, E>>,
        E: std::fmt::Display,
    {
        self.execute(operation, RetryPredicate::Transient).await
    }

    /// Execute operation with custom predicate closure
    pub async fn execute_with<F, T, E, Fut, P>(
        &self,
        operation: F,
        should_retry: P,
    ) -> RetryOutcome<T, E>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T, E>>,
        E: std::fmt::Display + Clone,
        P: Fn(&E) -> bool,
    {
        for attempt in 1..=self.config.max_attempts {
            match operation().await {
                Ok(result) => {
                    if attempt > 1 {
                        info!("Operation succeeded on attempt {}", attempt);
                    }
                    return RetryOutcome::Success {
                        result,
                        attempts: attempt,
                    };
                }
                Err(error) => {
                    debug!("Attempt {} failed: {}", attempt, error);

                    if attempt < self.config.max_attempts && should_retry(&error) {
                        let delay = self.config.get_delay(attempt);
                        warn!(
                            "Attempt {} failed, retrying in {:?}",
                            attempt, delay
                        );
                        sleep(delay).await;
                        continue;
                    }

                    if attempt == self.config.max_attempts {
                        warn!(
                            "Operation failed after {} attempts",
                            self.config.max_attempts
                        );
                        return RetryOutcome::Exhausted {
                            last_error: error,
                            attempts: attempt,
                        };
                    }

                    return RetryOutcome::Failure {
                        error,
                        attempts: attempt,
                    };
                }
            }
        }

        unreachable!()
    }
}

impl Default for Retry {
    fn default() -> Self {
        Self::new(RetryConfig::default())
    }
}

/// Circuit breaker for cascading failures
pub struct CircuitBreaker {
    failure_count: u32,
    failure_threshold: u32,
    is_open: bool,
    last_failure_time: Option<std::time::Instant>,
    cooldown_duration: Duration,
}

impl CircuitBreaker {
    pub fn new(failure_threshold: u32, cooldown_duration: Duration) -> Self {
        Self {
            failure_count: 0,
            failure_threshold,
            is_open: false,
            last_failure_time: None,
            cooldown_duration,
        }
    }

    pub fn allow(&mut self) -> bool {
        if !self.is_open {
            return true;
        }

        // Check if cooldown period has elapsed
        if let Some(last_failure) = self.last_failure_time {
            if last_failure.elapsed() > self.cooldown_duration {
                self.is_open = false;
                self.failure_count = 0;
                info!("Circuit breaker closed after cooldown");
                return true;
            }
        }

        false
    }

    pub fn record_failure(&mut self) {
        self.failure_count += 1;
        self.last_failure_time = Some(std::time::Instant::now());

        if self.failure_count >= self.failure_threshold {
            self.is_open = true;
            warn!(
                "Circuit breaker opened after {} failures",
                self.failure_count
            );
        }
    }

    pub fn record_success(&mut self) {
        self.failure_count = 0;
        if self.is_open {
            info!("Circuit breaker closed after success");
        }
        self.is_open = false;
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_retry_success() {
        let retry = Retry::new(RetryConfig::new(3));

        let mut attempt_count = 0;
        let operation = || async {
            attempt_count += 1;
            if attempt_count < 2 {
                Err::<(), String>("Temporary failure".to_string())
            } else {
                Ok(())
            }
        };

        let result = retry
            .execute(operation, RetryPredicate::OnMessage("Temporary"))
            .await;

        match result {
            RetryOutcome::Success { attempts, .. } => {
                assert_eq!(attempts, 2);
            }
            _ => panic!("Expected success"),
        }
    }

    #[tokio::test]
    async fn test_circuit_breaker() {
        let mut breaker = CircuitBreaker::new(3, Duration::from_secs(5));

        assert!(breaker.allow());
        breaker.record_failure();
        assert!(breaker.allow());
        breaker.record_failure();
        assert!(breaker.allow());
        breaker.record_failure();

        // Circuit should be open now
        assert!(!breaker.allow());

        // Wait for cooldown
        tokio::time::sleep(Duration::from_millis(5500)).await;

        // Circuit should be closed
        assert!(breaker.allow());
    }
}
