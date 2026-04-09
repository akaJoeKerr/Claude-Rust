//! Status command for Git status display
//!
//! Provides comprehensive git status information including branch,
//! staged files, unstaged files, and working tree state.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use git2::Repository;
use std::path::Path;

/// Status command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "status", about = "Show git repository status")]
pub struct StatusCommand {
    /// Show detailed file-by-file status
    #[clap(short = 'v', long)]
    pub detailed: bool,

    /// Show only modified files
    #[clap(long)]
    pub modified_only: bool,

    /// Show only untracked files
    #[clap(long)]
    pub untracked_only: bool,

    /// Show in JSON format
    #[clap(long)]
    pub json: bool,

    /// Show statistics summary
    #[clap(short = 's', long)]
    pub stats: bool,
}

impl StatusCommand {
    pub fn new() -> Self {
        Self {
            detailed: false,
            modified_only: false,
            untracked_only: false,
            json: false,
            stats: false,
        }
    }
}

impl Default for StatusCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for StatusCommand {
    fn name(&self) -> &'static str {
        "status"
    }

    fn description(&self) -> &'static str {
        "Show git repository status and changes"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::Git
    }

    fn requires_git(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let git_repo_path = ctx.git_repo_path.as_ref()
            .ok_or_else(|| CommandError::ExecutionFailed("Not in a git repository".to_string()))?;

        let repo = Repository::open(git_repo_path)
            .map_err(|e| CommandError::GitError(e))?;

        // Get repository info
        let head = repo.head()
            .map_err(|e| CommandError::GitError(e))?;

        // Get branch name
        let branch_name = head.shorthand()
            .unwrap_or("<no commits>")
            .to_string();

        // Get statuses
        let statuses = repo.statuses(None)
            .map_err(|e| CommandError::GitError(e))?;

        // Categorize changes
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let mut untracked = Vec::new();
        let mut conflicted = Vec::new();
        let mut renamed = Vec::new();

        for entry in statuses.iter() {
            let path = entry.path()
                .map(|p| p.to_string())
                .unwrap_or_else(|| "<unknown>".to_string());

            let status = entry.status();

            if status.contains(git2::Status::CONFLICTED) {
                conflicted.push((path.clone(), status));
            }

            if status.contains(git2::Status::INDEX_NEW) || status.contains(git2::Status::WT_NEW) {
                untracked.push((path.clone(), status));
            }

            if status.contains(git2::Status::INDEX_MODIFIED) {
                staged.push((path.clone(), status));
            }

            if status.contains(git2::Status::WT_MODIFIED) {
                unstaged.push((path.clone(), status));
            }

            if status.contains(git2::Status::INDEX_RENAMED) || status.contains(git2::Status::WT_RENAMED) {
                renamed.push((path.clone(), status));
            }

            if status.contains(git2::Status::INDEX_DELETED) || status.contains(git2::Status::WT_DELETED) {
                unstaged.push((format!("{} (deleted)", path), status));
            }
        }

        // Create status info
        let status_info = GitStatusInfo {
            branch: branch_name.clone(),
            staged: staged.len(),
            unstaged: unstaged.len(),
            untracked: untracked.len(),
            conflicted: conflicted.len(),
            renamed: renamed.len(),
            total: statuses.iter().count(),
        };

        if self.json {
            return Ok(CommandResult::success_with_data(
                serde_json::to_string_pretty(&status_info).unwrap(),
                serde_json::to_value(&status_info).unwrap_or_default(),
            ));
        }

        if self.stats {
            return Ok(CommandResult::success(format!(
                "Branch: {}\n\
                 Total changes: {}\n\
                 Staged: {}\n\
                 Unstaged: {}\n\
                 Untracked: {}\n\
                 Conflicted: {}",
                status_info.branch,
                status_info.total,
                status_info.staged,
                status_info.unstaged,
                status_info.untracked,
                status_info.conflicted,
            )));
        }

        // Build full status output
        let mut sections = Vec::new();
        sections.push(format!("On branch {}", status_info.branch));
        sections.push(String::new());

        // Staged changes
        if !staged.is_empty() && !self.untracked_only {
            sections.push("Staged changes to be committed:".to_string());
            if self.detailed {
                for (path, status) in &staged {
                    sections.push(format!("  {} - {:?}", path, status));
                }
            } else {
                for (path, _) in &staged {
                    sections.push(format!("  {}", path));
                }
            }
            sections.push(String::new());
        } else if !self.untracked_only {
            sections.push("No staged changes".to_string());
            sections.push(String::new());
        }

        // Unstaged changes
        if !unstaged.is_empty() && !self.untracked_only {
            sections.push("Changes not staged for commit:".to_string());
            if self.detailed {
                for (path, status) in &unstaged {
                    sections.push(format!("  {} - {:?}", path, status));
                }
            } else {
                for (path, _) in &unstaged {
                    sections.push(format!("  {}", path));
                }
            }
            sections.push(String::new());
        } else if !self.untracked_only && !self.modified_only {
            sections.push("No unstaged changes".to_string());
            sections.push(String::new());
        }

        // Untracked files
        if !untracked.is_empty() && !self.modified_only {
            sections.push("Untracked files:".to_string());
            if self.detailed {
                for (path, status) in &untracked {
                    sections.push(format!("  {} - {:?}", path, status));
                }
            } else {
                for (path, _) in &untracked {
                    sections.push(format!("  {}", path));
                }
            }
            sections.push(String::new());
        } else if !self.modified_only {
            sections.push("No untracked files".to_string());
            sections.push(String::new());
        }

        // Conflicted files
        if !conflicted.is_empty() {
            sections.push("Conflicted files:".to_string());
            for (path, status) in &conflicted {
                sections.push(format!("  {} - {:?}", path, status));
            }
            sections.push(String::new());
        }

        // Renamed files
        if !renamed.is_empty() {
            sections.push("Renamed files:".to_string());
            for (path, status) in &renamed {
                sections.push(format!("  {} - {:?}", path, status));
            }
            sections.push(String::new());
        }

        // Summary
        let mut summary_parts = Vec::new();
        if status_info.total > 0 {
            summary_parts.push(format!("{} total changes", status_info.total));
        }
        if status_info.staged > 0 {
            summary_parts.push(format!("{} staged", status_info.staged));
        }
        if status_info.unstaged > 0 {
            summary_parts.push(format!("{} unstaged", status_info.unstaged));
        }
        if status_info.untracked > 0 {
            summary_parts.push(format!("{} untracked", status_info.untracked));
        }

        if summary_parts.is_empty() {
            sections.push("Working tree clean".to_string());
        } else {
            let summary_info = if conflicted.is_empty() {
                summary_parts.join(", ")
            } else {
                format!("{} (with conflicts)", summary_parts.join(", "))
            };
            sections.push(format!("Working tree: {}", summary_info));
            sections.push(String::new());
            sections.push("Use 'git add <file>' to stage and 'git commit' to commit changes".to_string());
        }

        let message = sections.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::to_value(&status_info).unwrap_or_default(),
        ))
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude status",
            "claude status -v",
            "claude status --json",
            "claude status --stats",
            "claude status --modified-only",
        ]
    }
}

/// Git status information
#[derive(Debug, Clone, serde::Serialize)]
struct GitStatusInfo {
    branch: String,
    staged: usize,
    unstaged: usize,
    untracked: usize,
    conflicted: usize,
    renamed: usize,
    total: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_command_defaults() {
        let cmd = StatusCommand::new();
        assert!(!cmd.detailed);
        assert!(!cmd.modified_only);
        assert!(!cmd.untracked_only);
        assert!(!cmd.json);
    }

    #[test]
    fn test_status_command_builder() {
        let cmd = StatusCommand::new()
            .detailed()
            .json();

        assert!(cmd.detailed);
        assert!(cmd.json);
    }
}
