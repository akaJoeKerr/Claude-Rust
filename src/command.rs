//! Command system trait definition
//!
//! This module defines the core trait for all commands in claude-rs,
//! providing a unified interface for command execution, validation,
//! and context handling.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

use crate::types::Config;

/// Command execution context
///
/// Provides all necessary context for command execution including
/// workspace path, git repository access, configuration, and LLM client.
pub struct CommandContext {
    /// Workspace root directory
    pub workspace: PathBuf,
    
    /// Git repository (if available) - stored as path since git2::Repository isn't Sync
    pub git_repo_path: Option<PathBuf>,
    
    /// Project configuration
    pub config: Arc<Config>,
    
    /// Whether running in verbose mode
    pub verbose: bool,
    
    /// Whether running in dry-run mode
    pub dry_run: bool,
    
    /// User confirmation for destructive operations
    pub auto_confirm: bool,
}

impl Clone for CommandContext {
    fn clone(&self) -> Self {
        Self {
            workspace: self.workspace.clone(),
            git_repo_path: self.git_repo_path.clone(),
            config: Arc::clone(&self.config),
            verbose: self.verbose,
            dry_run: self.dry_run,
            auto_confirm: self.auto_confirm,
        }
    }
}

impl CommandContext {
    /// Create a new command context
    pub fn new(workspace: PathBuf, config: Arc<Config>) -> Self {
        let git_repo_path = Self::find_git_repo(&workspace);
        
        Self {
            workspace,
            git_repo_path,
            config,
            verbose: false,
            dry_run: false,
            auto_confirm: false,
        }
    }
    
    /// Find git repository path if available
    fn find_git_repo(workspace: &PathBuf) -> Option<PathBuf> {
        git2::Repository::discover(workspace).ok().map(|repo| {
            repo.path().parent().unwrap_or(workspace).to_path_buf()
        })
    }
    
    /// Check if we're in a git repository
    pub fn in_git_repo(&self) -> bool {
        self.git_repo_path.is_some()
    }
    
    /// Get current git branch name
    pub fn current_branch(&self) -> Option<String> {
        self.git_repo_path.as_ref().and_then(|repo_path| {
            match git2::Repository::open(repo_path) {
                Ok(repo) => {
                        repo.head().ok().and_then(|head| head.shorthand().map(|s| s.to_string()))
                                    },
                Err(_) => None,
            }
        })
    }
    
    /// Get git status summary
    pub fn git_status(&self) -> Result<GitStatusSummary> {
        let repo_path = self.git_repo_path.as_ref()
            .context("Not in a git repository")?;
        
        let repo = git2::Repository::open(repo_path)
            .context("Failed to open git repository")?;
        
        let statuses = repo.statuses(None)?;
        let mut summary = GitStatusSummary::default();
        
        for entry in statuses.iter() {
            let status = entry.status();
            if status.is_index_new() || status.is_wt_new() {
                summary.untracked += 1;
            }
            if status.is_index_modified() || status.is_wt_modified() {
                summary.modified += 1;
            }
            if status.is_index_deleted() || status.is_wt_deleted() {
                summary.deleted += 1;
            }
            if status.is_index_renamed() || status.is_wt_renamed() {
                summary.renamed += 1;
            }
            if status.is_conflicted() {
                summary.conflicted += 1;
            }
            if entry.path().is_some() {
                summary.total_files += 1;
            }
        }
        
        Ok(summary)
    }
}

/// Git status summary
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitStatusSummary {
    pub untracked: usize,
    pub modified: usize,
    pub deleted: usize,
    pub renamed: usize,
    pub conflicted: usize,
    pub total_files: usize,
}

impl GitStatusSummary {
    /// Check if there are any changes
    pub fn has_changes(&self) -> bool {
        self.total_files > 0
    }
    
    /// Check if there are conflicts
    pub fn has_conflicts(&self) -> bool {
        self.conflicted > 0
    }
    
    /// Get a human-readable summary
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.untracked > 0 {
            parts.push(format!("{} untracked", self.untracked));
        }
        if self.modified > 0 {
            parts.push(format!("{} modified", self.modified));
        }
        if self.deleted > 0 {
            parts.push(format!("{} deleted", self.deleted));
        }
        if self.conflicted > 0 {
            parts.push(format!("{} conflicted", self.conflicted));
        }
        
        if parts.is_empty() {
            "Working tree clean".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// Command execution result
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", content = "data")]
pub enum CommandResult {
    /// Command executed successfully
    Success {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<serde_json::Value>,
    },
    
    /// Command partially succeeded with warnings
    Partial {
        message: String,
        warnings: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<serde_json::Value>,
    },
    
    /// Command failed with error
    Failed {
        error: String,
        suggestions: Vec<String>,
    },
}

impl CommandResult {
    /// Create a successful result
    pub fn success(message: impl Into<String>) -> Self {
        Self::Success {
            message: message.into(),
            data: None,
        }
    }
    
    /// Create a successful result with data
    pub fn success_with_data(
        message: impl Into<String>,
        data: serde_json::Value,
    ) -> Self {
        Self::Success {
            message: message.into(),
            data: Some(data),
        }
    }
    
    /// Create a partial result
    pub fn partial(
        message: impl Into<String>,
        warnings: Vec<String>,
    ) -> Self {
        Self::Partial {
            message: message.into(),
            warnings,
            data: None,
        }
    }
    
    /// Create a partial result with data
    pub fn partial_with_data(
        message: impl Into<String>,
        warnings: Vec<String>,
        data: serde_json::Value,
    ) -> Self {
        Self::Partial {
            message: message.into(),
            warnings,
            data: Some(data),
        }
    }
    
    /// Create a failed result
    pub fn failed(error: impl Into<String>) -> Self {
        Self::Failed {
            error: error.into(),
            suggestions: Vec::new(),
        }
    }
    
    /// Create a failed result with suggestions
    pub fn failed_with_suggestions(
        error: impl Into<String>,
        suggestions: Vec<String>,
    ) -> Self {
        Self::Failed {
            error: error.into(),
            suggestions,
        }
    }
    
    /// Check if result represents success
    pub fn is_success(&self) -> bool {
        matches!(self, CommandResult::Success { .. })
    }
    
    /// Check if result represents failure
    pub fn is_failed(&self) -> bool {
        matches!(self, CommandResult::Failed { .. })
    }
}

/// Command error types
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("Workspace not found: {0}")]
    WorkspaceNotFound(String),
    
    #[error("Git error: {0}")]
    GitError(#[from] git2::Error),
    
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    
    #[error("Configuration error: {0}")]
    ConfigError(String),
    
    #[error("Validation error: {0}")]
    Validation(String),
    
    #[error("Command execution failed: {0}")]
    ExecutionFailed(String),
    
    #[error("LLM error: {0}")]
    LlmError(String),
}

impl From<anyhow::Error> for CommandError {
    fn from(err: anyhow::Error) -> Self {
        Self::ExecutionFailed(err.to_string())
    }
}

/// Core trait for all commands
///
/// All commands must implement this trait to be registered and executed
/// through the command system.
#[async_trait::async_trait]
pub trait Command: Send + Sync {
    /// Get the command name (e.g., "commit", "init")
    fn name(&self) -> &'static str;
    
    /// Get a brief description of what the command does
    fn description(&self) -> &'static str;
    
    /// Check if this command requires a git repository
    fn requires_git(&self) -> bool {
        false
    }
    
    /// Check if this command requires a workspace
    fn requires_workspace(&self) -> bool {
        false
    }
    
    /// Get the category of this command (for grouping in help)
    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }
    
    /// Execute the command with the given context
    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError>;
    
    /// Get the JSON schema for command input validation (optional)
    fn input_schema(&self) -> Option<serde_json::Value> {
        None
    }
    
    /// Get example usage of this command
    fn examples(&self) -> Vec<&'static str> {
        Vec::new()
    }
    
    /// Get help text for this command (optional, falls back to description)
    fn help(&self) -> Option<&'static str> {
        None
    }
}

/// Command categories for organizing commands in help
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandCategory {
    /// General commands (init, version, etc.)
    General,
    
    /// Git-related commands (commit, review, etc.)
    Git,
    
    /// Project commands (brief, advisor, etc.)
    Project,
    
    /// System commands (config, diagnostics, etc.)
    System,
    
    /// Development commands (test, build, etc.)
    Development,
    
    /// Custom commands
    Custom,
}

impl CommandCategory {
    /// Get the display name for this category
    pub fn display_name(&self) -> &'static str {
        match self {
            CommandCategory::General => "General",
            CommandCategory::Git => "Git",
            CommandCategory::Project => "Project",
            CommandCategory::System => "System",
            CommandCategory::Development => "Development",
            CommandCategory::Custom => "Custom",
        }
    }
    
    /// Get sorting priority for categories (lower = first)
    pub fn priority(&self) -> usize {
        match self {
            CommandCategory::General => 0,
            CommandCategory::Git => 1,
            CommandCategory::Project => 2,
            CommandCategory::System => 3,
            CommandCategory::Development => 4,
            CommandCategory::Custom => 999,
        }
    }
}

/// Input validation helper
#[derive(Debug, Clone)]
pub struct InputValidator {
    required_fields: Vec<String>,
    optional_fields: Vec<String>,
}

impl InputValidator {
    /// Create a new input validator
    pub fn new() -> Self {
        Self {
            required_fields: Vec::new(),
            optional_fields: Vec::new(),
        }
    }
    
    /// Add a required field
    pub fn require(mut self, field: impl Into<String>) -> Self {
        self.required_fields.push(field.into());
        self
    }
    
    /// Add an optional field
    pub fn optional(mut self, field: impl Into<String>) -> Self {
        self.optional_fields.push(field.into());
        self
    }
    
    /// Validate input against requirements
    pub fn validate(&self, input: &serde_json::Value) -> Result<(), CommandError> {
        if let Some(obj) = input.as_object() {
            for field in &self.required_fields {
                if !obj.contains_key(field) {
                    return Err(CommandError::Validation(format!(
                        "Missing required field: {}",
                        field
                    )));
                }
            }
            Ok(())
        } else {
            Err(CommandError::Validation(
                "Input must be an object".to_string(),
            ))
        }
    }
    
    /// Generate a JSON schema for validation
    pub fn to_schema(&self) -> serde_json::Value {
        let mut properties = serde_json::Map::new();
        
        for field in &self.required_fields {
            properties.insert(
                field.clone(),
                json!({
                    "type": "string",
                    "description": format!("Required field: {}", field)
                }),
            );
        }
        
        for field in &self.optional_fields {
            properties.insert(
                field.clone(),
                json!({
                    "type": "string",
                    "description": format!("Optional field: {}", field)
                }),
            );
        }
        
        json!({
            "type": "object",
            "properties": properties,
            "required": self.required_fields
        })
    }
}

impl Default for InputValidator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_command_result_success() {
        let result = CommandResult::success("Test succeeded");
        assert!(result.is_success());
        assert!(!result.is_failed());
    }
    
    #[test]
    fn test_command_result_failed() {
        let result = CommandResult::failed("Test failed");
        assert!(!result.is_success());
        assert!(result.is_failed());
    }
    
    #[test]
    fn test_git_status_summary() {
        let summary = GitStatusSummary {
            modified: 5,
            untracked: 2,
            deleted: 1,
            ..Default::default()
        };
        
        assert!(summary.has_changes());
        assert_eq!(summary.summary(), "2 untracked, 5 modified, 1 deleted");
    }
    
    #[test]
    fn test_input_validator() {
        let validator = InputValidator::new()
            .require("name")
            .optional("description");
        
        // Valid input
        let valid_input = json!({"name": "test"});
        assert!(validator.validate(&valid_input).is_ok());
        
        // Invalid input (missing required field)
        let invalid_input = json!({"description": "test"});
        assert!(validator.validate(&invalid_input).is_err());
    }
    
    #[test]
    fn test_command_category_priority() {
        assert!(CommandCategory::General.priority() < CommandCategory::Git.priority());
        assert_eq!(CommandCategory::Custom.priority(), 999);
    }
}


