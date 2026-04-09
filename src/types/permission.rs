//! Permission system

use serde::{Deserialize, Serialize};

/// Permission mode for tool execution
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Ask user for approval on every tool call
    Ask,
    /// Automatically approve reads, ask for writes/destructive ops
    Default,
    /// Automatically approve all file edits
    AcceptEdits,
    /// Bypass all permission checks (dangerous)
    Bypass,
}

impl std::fmt::Display for PermissionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PermissionMode::Ask => write!(f, "ask"),
            PermissionMode::Default => write!(f, "default"),
            PermissionMode::AcceptEdits => write!(f, "accept-edits"),
            PermissionMode::Bypass => write!(f, "bypass"),
        }
    }
}

/// Permission decision
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    Allow,
    Ask { reason: String },
    Deny { reason: String },
}

/// Permission check result
#[derive(Debug, Clone)]
pub struct PermissionCheck {
    pub decision: PermissionDecision,
    pub matched_rule: Option<String>,
}

/// Bash command result with safety classification
#[derive(Debug, Clone)]
pub struct BashCommandAnalysis {
    pub is_safe: bool,
    pub reason: String,
    pub command: String,
    pub git_reversibility: Option<crate::permissions::ReversibilityResult>,
}

impl PermissionCheck {
    pub fn allow() -> Self {
        Self {
            decision: PermissionDecision::Allow,
            matched_rule: None,
        }
    }

    pub fn ask(reason: impl Into<String>) -> Self {
        Self {
            decision: PermissionDecision::Ask {
                reason: reason.into(),
            },
            matched_rule: None,
        }
    }

    pub fn deny(reason: impl Into<String>) -> Self {
        Self {
            decision: PermissionDecision::Deny {
                reason: reason.into(),
            },
            matched_rule: None,
        }
    }

    pub fn with_rule(mut self, rule: impl Into<String>) -> Self {
        self.matched_rule = Some(rule.into());
        self
    }
}
