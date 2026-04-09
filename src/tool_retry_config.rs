//! Per-tool retry configuration

use crate::types::Tool;
use crate::retry::{RetryConfig, RetryPredicate};
use std::sync::Arc;

/// Tool retry policy
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolRetryPolicy {
    /// Never retry this tool
    Never,
    /// Retry with default policy
    Default,
    /// Retry with custom attempts
    Custom(u32),
    /// Retry only on certain errors
    Conditional(RetryPredicate),
}

impl ToolRetryPolicy {
    /// Check if retry should happen
    pub fn should_retry(&self, attempt: u32, error: &str) -> bool {
        match self {
            ToolRetryPolicy::Never => false,
            ToolRetryPolicy::Default => attempt < 3 && Self::is_transient(error),
            ToolRetryPolicy::Custom(max_attempts) => attempt < *max_attempts && Self::is_transient(error),
            ToolRetryPolicy::Conditional(predicate) => match predicate {
                RetryPredicate::Never => false,
                RetryPredicate::Always => true,
                RetryPredicate::OnMessage(msg) => error.contains(msg),
                RetryPredicate::OnContains(substr) => error.contains(substr),
                RetryPredicate::Transient => Self::is_transient(error),
            },
        }
    }

    /// Get retry config for this policy
    pub fn into_retry_config(self) -> RetryConfig {
        let max_attempts = match self {
            ToolRetryPolicy::Never => 1,
            ToolRetryPolicy::Default => 3,
            ToolRetryPolicy::Custom(n) => n,
            ToolRetryPolicy::Conditional(_) => 3,
        };

        RetryConfig::exponential_backoff()
    }

    /// Check if error is transient
    fn is_transient(error: &str) -> bool {
        let lower = error.to_lowercase();
        lower.contains("timeout")
            || lower.contains("connection")
            || lower.contains("network")
            || lower.contains("503")
            || lower.contains("502")
            || lower.contains("429")
            || lower.contains("rate limit")
    }
}

/// Default retry policies for different tool types
pub fn default_tool_retry_policy(tool_name: &str) -> ToolRetryPolicy {
    match tool_name {
        // Never retry destructive operations
        "file_write" | "file_edit" => ToolRetryPolicy::Never,
        "bash" => ToolRetryPolicy::Conditional(RetryPredicate::Transient),
        "agent" | "agent_with_isolation" => ToolRetryPolicy::Conditional(RetryPredicate::Transient),
        // Web operations - retry on transient errors
        "web_fetch" | "web_search" => ToolRetryPolicy::Conditional(RetryPredicate::Transient),
        // File read operations - can retry
        "file_read" => ToolRetryPolicy::Conditional(RetryPredicate::Transient),
        // Search operations - can retry
        "glob" | "grep" => ToolRetryPolicy::Conditional(RetryPredicate::Transient),
        // Default policy for others
        _ => ToolRetryPolicy::Default,
    }
}

/// Check if bash command is destructive
fn is_destructive_bash_operation(command: &str) -> bool {
    let lower = command.to_lowercase();
    lower.contains("rm")
        || lower.contains("delete")
        || lower.contains("wipe")
        || lower.contains("shutdown")
        || lower.contains("reboot")
        || lower.contains("mv") && command.len() < 50
        || lower.contains(">")
}

/// Tool retry configuration builder
pub struct ToolRetryConfigBuilder {
    policies: std::collections::HashMap<String, ToolRetryPolicy>,
}

impl ToolRetryConfigBuilder {
    pub fn new() -> Self {
        let mut policies = std::collections::HashMap::new();

        // Set default policies
        policies.insert("file_write".to_string(), ToolRetryPolicy::Never);
        policies.insert("file_edit".to_string(), ToolRetryPolicy::Never);
        policies.insert("web_fetch".to_string(), ToolRetryPolicy::Conditional(RetryPredicate::Transient));
        policies.insert("web_search".to_string(), ToolRetryPolicy::Conditional(RetryPredicate::Transient));
        policies.insert("bash".to_string(), ToolRetryPolicy::Default);

        Self { policies }
    }

    /// Set a custom policy for a specific tool
    pub fn set_policy(mut self, tool_name: impl Into<String>, policy: ToolRetryPolicy) -> Self {
        self.policies.insert(tool_name.into(), policy);
        self
    }

    /// Set multiple policies at once
    pub fn set_policies(
        mut self,
        policies: impl IntoIterator<Item = (String, ToolRetryPolicy)>,
    ) -> Self {
        for (name, policy) in policies {
            self.policies.insert(name, policy);
        }
        self
    }

    /// Get the policy for a specific tool
    pub fn get_policy(&self, tool_name: &str) -> Option<&ToolRetryPolicy> {
        self.policies.get(tool_name)
    }

    /// Get the policy for a tool, falling back to default if not set
    pub fn get_policy_or_default(&self, tool_name: &str) -> ToolRetryPolicy {
        self.get_policy(tool_name)
            .copied()
            .unwrap_or_else(|| default_tool_retry_policy(tool_name))
    }

    /// Build the final configuration
    pub fn build(self) -> ToolRetryConfig {
        ToolRetryConfig {
            policies: self.policies,
        }
    }
}

impl Default for ToolRetryConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Final tool retry configuration
pub struct ToolRetryConfig {
    policies: std::collections::HashMap<String, ToolRetryPolicy>,
}

impl ToolRetryConfig {
    /// Get the policy for a tool
    pub fn get_policy(&self, tool_name: &str) -> Option<&ToolRetryPolicy> {
        self.policies.get(tool_name)
    }

    /// Get policy or default
    pub fn get_policy_or_default(&self, tool_name: &str) -> ToolRetryPolicy {
        self.get_policy(tool_name)
            .copied()
            .unwrap_or_else(|| default_tool_retry_policy(tool_name))
    }

    /// Should a tool be given the opportunity to retry?
    pub fn can_retry(&self, tool_name: &str, attempt: u32, error: &str) -> bool {
        self.get_policy_or_default(tool_name)
            .should_retry(attempt, error)
    }

    /// Get retry config for a tool
    pub fn get_retry_config(&self, tool_name: &str) -> RetryConfig {
        self.get_policy_or_default(tool_name).into_retry_config()
    }
}

impl Default for ToolRetryConfig {
    fn default() -> Self {
        ToolRetryConfigBuilder::new().build()
    }
}

/// Configuration for tool-specific retry policies
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RetryPolicyConfig {
    pub policy: String,  // "never", "default", "custom:N", "conditional"
    pub max_attempts: Option<u32>,
    pub predicate_type: Option<String>,  // "transient", "always", "message:X", "contains:Y"
}

impl RetryPolicyConfig {
    pub fn parse(config: &RetryPolicyConfig) -> ToolRetryPolicy {
        match config.policy.as_str() {
            "never" => ToolRetryPolicy::Never,
            "default" => ToolRetryPolicy::Default,
            "custom" => {
                let attempts = config.max_attempts.unwrap_or(3);
                ToolRetryPolicy::Custom(attempts)
            }
            "conditional" => {
                let predicate = match config.predicate_type.as_deref() {
                    Some("transient") => RetryPredicate::Transient,
                    Some("always") => RetryPredicate::Always,
                    Some(msg) if msg.starts_with("message:") => {
                        let message = msg[msg.find(':').unwrap() + 1..].trim();
                        RetryPredicate::OnMessage(Box::leak(message.to_string().into_boxed_str()))
                    }
                    Some(cont) if cont.starts_with("contains:") => {
                        let contains = cont[cont.find(':').unwrap() + 1..].trim();
                        RetryPredicate::OnContains(Box::leak(contains.to_string().into_boxed_str()))
                    }
                    _ => RetryPredicate::Transient,
                };
                ToolRetryPolicy::Conditional(predicate)
            }
            _ => ToolRetryPolicy::Default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_retry_policies() {
        let policy = default_tool_retry_policy("file_write");
        assert!(matches!(policy, ToolRetryPolicy::Never));

        let policy = default_tool_retry_policy("bash");
        assert!(matches!(policy, ToolRetryPolicy::Default));
    }

    #[test]
    fn test_custom_retry_policy() {
        let config = ToolRetryConfigBuilder::new()
            .set_policy("file_read", ToolRetryPolicy::Custom(5))
            .build();

        let policy = config.get_policy("file_read");
        assert!(matches!(policy, Some(ToolRetryPolicy::Custom(5))));
    }

    #[test]
    fn test_retry_logic() {
        let policy = ToolRetryPolicy::Default;

        // Transient error should retry
        assert!(policy.should_retry(1, "connection timeout"));
        assert!(!policy.should_retry(3, "connection timeout")); // Too many attempts

        // Non-transient error shouldn't retry
        assert!(!policy.should_retry(1, "permission denied"));
    }

    #[test]
    fn test_config_parsing() {
        let config = RetryPolicyConfig {
            policy: "conditional".to_string(),
            max_attempts: None,
            predicate_type: Some("transient".to_string()),
        };

        let policy = RetryPolicyConfig::parse(&config);
        match policy {
            ToolRetryPolicy::Conditional(RetryPredicate::Transient) => {}
            _ => panic!("Expected Conditional transient"),
        }
    }
}

// All test functions omitted
