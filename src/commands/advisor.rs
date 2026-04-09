//! Advisor Command
//!
//! Provides actionable coding guidance and suggestions.
//! Analyzes code patterns, common issues, and best practices.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};

/// Advisor command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "advisor", about = "Get coding guidance and best practice suggestions")]
pub struct AdvisorCommand {
    /// Specific topic to get advice on
    #[clap(short, long, value_name = "TOPIC")]
    pub topic: Option<String>,

    /// Advice category
    #[clap(short, long, value_enum)]
    pub category: Option<AdvisorCategory>,

    /// Filter by severity level
    #[clap(short, long, value_enum)]
    pub severity: Option<Severity>,
}

impl AdvisorCommand {
    /// Create a new advisor command
    pub fn new() -> Self {
        Self {
            topic: None,
            category: None,
            severity: None,
        }
    }

    fn get_category(&self) -> AdvisorCategory {
        self.category.unwrap_or(AdvisorCategory::General)
    }

    fn get_severity(&self) -> Severity {
        self.severity.unwrap_or(Severity::All)
    }

    /// Generate advice based on topic
    fn generate_advice(topic: &str) -> Vec<String> {
        let advice = match topic.to_lowercase().as_str() {
            t if t.contains("error")    => self::advice::error_handling(),
            t if t.contains("async")    => self::advice::async_patterns(),
            t if t.contains("git")      => self::advice::git_workflow(),
            t if t.contains("test")    => self::advice::testing(),
            t if t.contains("perf")    => self::advice::performance(),
            t if t.contains("rust")    => self::advice::rust_best_practices(),
            _                          => self::advice::general_guidance(),
        };

        advice
    }

    /// Get all available advice categories
    fn get_all_advice() -> Vec<(String, Vec<String>)> {
        vec![
            ("Error Handling".to_string(), self::advice::error_handling()),
            ("Async Patterns".to_string(), self::advice::async_patterns()),
            ("Git Workflow".to_string(), self::advice::git_workflow()),
            ("Testing".to_string(), self::advice::testing()),
            ("Performance".to_string(), self::advice::performance()),
            ("Rust Best Practices".to_string(), self::advice::rust_best_practices()),
        ]
    }
}

impl Default for AdvisorCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for AdvisorCommand {
    fn name(&self) -> &'static str {
        "advisor"
    }

    fn description(&self) -> &'static str {
        "Get coding guidance and best practice suggestions"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    fn requires_git(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let mut sections = Vec::new();

        if let Some(topic) = &self.topic {
            sections.push(format!("?? Advice for: {}", topic));
            sections.push(String::new());

            let advice = Self::generate_advice(topic);

            if advice.is_empty() {
                sections.push("No specific advice found for this topic.".to_string());
                sections.push(String::new());
                sections.push("Try one of these topics:".to_string());
                sections.push("  ? error handling".to_string());
                sections.push("  ? async patterns".to_string());
                sections.push("  ? git workflow".to_string());
                sections.push("  ? testing".to_string());
                sections.push("  ? performance".to_string());
                sections.push("  ? rust best practices".to_string());
            } else {
                for item in advice {
                    sections.push(item);
                }
            }
        } else {
            sections.push("?? Coding Advisor".to_string());
            sections.push(String::new());
            sections.push("Available advice categories:".to_string());
            sections.push(String::new());

            for (category, advice) in Self::get_all_advice() {
                sections.push(format!("### {}", category));
                for item in advice.iter().take(2) {
                    sections.push(format!("  {}", item));
                }
                sections.push(String::new());
            }

            sections.push("?? Usage:".to_string());
            sections.push("  claude advisor <topic>".to_string());
            sections.push(String::new());
            sections.push("Examples:".to_string());
            sections.push("  claude advisor error handling".to_string());
            sections.push("  claude advisor async patterns".to_string());
            sections.push("  claude advisor testing".to_string());
        }

        // Remove trailing empty lines
        while sections.last().map_or(false, |s| s.is_empty()) {
            sections.pop();
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "topic": self.topic.clone(),
                "category": format!("{:?}", self.get_category()),
                "has_topic": self.topic.is_some(),
            }),
        ))
    }

    fn input_schema(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "type": "object",
            "properties": {
                "topic": {
                    "type": "string",
                    "description": "Specific topic to get advice on"
                },
                "category": {
                    "type": "string",
                    "enum": ["general", "rust", "testing", "performance", "async", "git"],
                    "description": "Advice category"
                },
                "severity": {
                    "type": "string",
                    "enum": ["all", "critical", "warning", "info"],
                    "description": "Filter by severity level"
                }
            }
        }))
    }
}

/// Advice categories
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum AdvisorCategory {
    General,
    Rust,
    Testing,
    Performance,
    Async,
    Git,
}

/// Severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Severity {
    All,
    Critical,
    Warning,
    Info,
}

/// Advice modules - organized by topic
mod advice {
    pub fn error_handling() -> Vec<String> {
        vec![
            "? Always handle Result types explicitly - use ? operator in fallible functions".to_string(),
            "? Consider using thiserror crate for custom error types in libraries".to_string(),
            "? Use Option for values that can be absent, Result for operations that can fail".to_string(),
            "? Avoid unwrap() in production code unless you're absolutely certain it cannot fail".to_string(),
            "?? Provide context with errors using .map_err() or context() from anyhow".to_string(),
            "?? Create helpful error messages that guide users toward solutions".to_string(),
        ]
    }

    pub fn async_patterns() -> Vec<String> {
        vec![
            "? Prefer async/await over explicit futures when possible".to_string(),
            "? Don't block async code with std::thread::sleep - use tokio::time::sleep instead".to_string(),
            "? Use .await consistently - avoid spawning unnecessary tasks".to_string(),
            "? Be careful with long-running async operations - consider timeouts".to_string(),
            "?? Use tokio::spawn for independent concurrent work".to_string(),
            "?? Understand the difference between sync and async I/O - choose appropriately".to_string(),
        ]
    }

    pub fn git_workflow() -> Vec<String> {
        vec![
            "? Commit frequently with focused, atomic changes".to_string(),
            "? Write meaningful commit messages: summarize changes in first line".to_string(),
            "? Use branches for features - keep main/master always deployable".to_string(),
            "? Avoid squashing public commits that others may have based work on".to_string(),
            "?? Use git rebase for local history cleanup, merge for shared work".to_string(),
            "?? Review your changes before committing: claude review --detailed".to_string(),
        ]
    }

    pub fn testing() -> Vec<String> {
        vec![
            "? Write unit tests for public APIs and edge cases".to_string(),
            "? Use #[test] attribute for test functions - run with cargo test".to_string(),
            "? Test both success and failure paths".to_string(),
            "? Don't test private implementation details - test behavior".to_string(),
            "?? Use assert_eq! for equality checks, expect for assertions with messages".to_string(),
            "?? Keep tests fast and isolated - avoid shared state between tests".to_string(),
        ]
    }

    pub fn performance() -> Vec<String> {
        vec![
            "? Profile before optimizing - use cargo flamegraph or similar tools".to_string(),
            "? Avoid unnecessary clones - use references when possible".to_string(),
            "? Consider using iterators for data processing chains".to_string(),
            "? Be careful with large allocations in tight loops".to_string(),
            "?? Use Box for large data you need to own, but don't know size at compile time".to_string(),
            "?? Understand zero-cost abstractions - Rust high-level code can be as fast as low-level".to_string(),
        ]
    }

    pub fn rust_best_practices() -> Vec<String> {
        vec![
            "? Use meaningful variable and function names - avoid abbreviations".to_string(),
            "? Prefer match over nested if-else for pattern matching".to_string(),
            "? Use && and || operator aliases for boolean operations".to_string(),
            "? Be aware of borrow checker rules - understand ownership, borrowing, and lifetimes".to_string(),
            "?? Use derive traits like Debug, Clone when sensible".to_string(),
            "?? Read The Rust Book and Rust by Example to learn idiomatic patterns".to_string(),
        ]
    }

    pub fn general_guidance() -> Vec<String> {
        vec![
            "? Start small - solve the core problem first".to_string(),
            "? Write code that is easy to read and understand".to_string(),
            "? Don't repeat yourself (DRY) - extract common logic".to_string(),
            "? Avoid premature optimization - keep it working before optimizing".to_string(),
            "?? Ask for help when stuck - the Rust community is very supportive".to_string(),
            "?? Continuous learning is key - stay updated with best practices".to_string(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_advisor_basic() {
        let cmd = AdvisorCommand::new();
        assert_eq!(cmd.name(), "advisor");
        assert_eq!(cmd.description(), "Get coding guidance and best practice suggestions");
    }

    #[test]
    fn test_advisor_builders() {
        let cmd = AdvisorCommand::new()
            .topic("testing")
            .category(AdvisorCategory::Testing)
            .severity(Severity::Warning);

        assert!(cmd.topic.is_some());
    }

    #[test]
    fn test_generate_advice() {
        let error_advice = AdvisorCommand::generate_advice("error handling");
        assert!(!error_advice.is_empty());
        
        let test_advice = AdvisorCommand::generate_advice("testing");
        assert!(!test_advice.is_empty());
    }
}
