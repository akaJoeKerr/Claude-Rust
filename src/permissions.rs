//! Permission checking logic
//!
//! Extended with ARITY path-based system from OpenCode

use crate::types::{permission::*, tool::*};
use crate::types::{ToolContext, ToolInput};
use anyhow::Result;

// Re-export git safety and bash security modules
pub mod bash_security;
pub mod git_safety;
pub mod read_only_validator;
pub use bash_security::{BashSecurityAnalyzer, BashSecurityResult, DangerousPattern};
pub use git_safety::{GitSafetyChecker, ReversibilityResult};
pub use read_only_validator::{ReadOnlyAnalysis, ReadOnlyStatus, ReadOnlyValidator};

// ARITY path-based permission system (from OpenCode)
// Note: module is in 'permission' not 'permissions'
use crate::permission::arity::{ArityRule, ArityTable};

/// Permission checker
#[derive(Clone)]
pub struct PermissionChecker {
    mode: PermissionMode,
    always_deny_rules: Vec<String>,
    always_ask_rules: Vec<String>,
    arity_table: Option<ArityTable>,
}

impl PermissionChecker {
    pub fn new(mode: PermissionMode) -> Self {
        Self {
            mode,
            always_deny_rules: Vec::new(),
            always_ask_rules: Vec::new(),
            arity_table: None,
        }
    }

    pub fn with_rules(mut self, deny: Vec<String>, ask: Vec<String>) -> Self {
        self.always_deny_rules = deny;
        self.always_ask_rules = ask;
        self
    }

    pub fn with_arity_table(mut self, table: ArityTable) -> Self {
        self.arity_table = Some(table);
        self
    }

    /// Check if a tool requires permission before execution
    pub fn check(&self, tool: &dyn Tool, input: &ToolInput, ctx: &ToolContext) -> PermissionCheck {
        // First check ARITY path-based permissions
        if let Some(table) = &self.arity_table {
            let tool_name = tool.name();
            let path_opt = tool.get_path(input);
            let path_ref: Option<&std::path::Path> =
                path_opt.as_deref().map(|s| std::path::Path::new(s));

            if table.check(tool_name, path_ref) == ArityRule::Deny {
                return PermissionCheck::deny("Path-based rule: denied".to_string());
            }
            if table.check(tool_name, path_ref) == ArityRule::Ask {
                return PermissionCheck::ask("Path-based rule: requires approval".to_string());
            }
        }

        // Check always deny rules next
        for rule in &self.always_deny_rules {
            if self.matches_rule(tool, input, rule) {
                return PermissionCheck::deny(format!("Tool matched deny rule: {}", rule))
                    .with_rule(rule.clone());
            }
        }

        // Check always ask rules
        for rule in &self.always_ask_rules {
            if self.matches_rule(tool, input, rule) {
                return PermissionCheck::ask(format!("Tool matched ask rule: {}", rule))
                    .with_rule(rule.clone());
            }
        }

        // Apply permission mode logic
        match self.mode {
            PermissionMode::Bypass => {
                // Bypass mode: no checks
                PermissionCheck::allow()
            }
            PermissionMode::Ask => {
                // Ask mode: always ask
                PermissionCheck::ask("Permission mode requires approval for all tools")
            }
            PermissionMode::AcceptEdits => {
                // Accept edits mode: file edits are auto-approved, rest ask
                if tool.name() == "FileWrite" || tool.name() == "FileEdit" {
                    PermissionCheck::allow()
                } else if tool.is_read_only(input) {
                    PermissionCheck::allow()
                } else {
                    PermissionCheck::ask("Non-file-edit tools require approval")
                }
            }
            PermissionMode::Default => {
                // Default mode: read-only allowed, writes ask
                if tool.is_read_only(input) {
                    PermissionCheck::allow()
                } else if tool.requires_permission(input) {
                    PermissionCheck::ask("Tool requires explicit permission")
                } else {
                    PermissionCheck::allow()
                }
            }
        }
    }

    /// Check if a Bash command is safe to execute
    pub fn check_bash_command(&self, command: &str) -> BashCommandAnalysis {
        let cmd_lower = command.to_lowercase();

        // Known destructive patterns
        let destructive_patterns = [
            "rm -rf",
            "rm -r",
            "del /f",
            "echo >",
            "dd",
            "mkfs",
            "format",
            "fdisk",
            "truncate -s0",
        ];

        let is_destructive = destructive_patterns.iter().any(|p| cmd_lower.contains(p));

        if is_destructive {
            BashCommandAnalysis {
                is_safe: false,
                reason: "Command contains destructive pattern".to_string(),
                command: command.to_string(),
                git_reversibility: None,
            }
        } else if self.mode == PermissionMode::Bypass {
            BashCommandAnalysis {
                is_safe: true,
                reason: "Bypass mode enabled".to_string(),
                command: command.to_string(),
                git_reversibility: None,
            }
        } else {
            BashCommandAnalysis {
                is_safe: true,
                reason: "No destructive patterns detected".to_string(),
                command: command.to_string(),
                git_reversibility: None,
            }
        }
    }

    /// Match a tool/input against a rule pattern
    /// Pattern format: "tool_name" or "tool_name *" or "tool_name pattern"
    fn matches_rule(&self, tool: &dyn Tool, input: &ToolInput, rule: &str) -> bool {
        let parts: Vec<&str> = rule.trim().split_whitespace().collect();

        if parts.is_empty() {
            return false;
        }

        // Check tool name match
        if parts[0] != tool.name() {
            return false;
        }

        // If only tool name specified, it's a match
        if parts.len() == 1 {
            return true;
        }

        // Simple pattern matching for tool input
        // This is a basic implementation - could be enhanced with proper pattern matching
        let rule_pattern = parts[1..].join(" ");
        let input_str = serde_json::to_string(input).unwrap_or_default();
        input_str.contains(&rule_pattern)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_mode_display() {
        assert_eq!(PermissionMode::Default.to_string(), "default");
        assert_eq!(PermissionMode::Bypass.to_string(), "bypass");
    }
}
