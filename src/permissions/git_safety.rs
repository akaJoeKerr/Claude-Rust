//! Git Safety Checker - Detects reversible git operations before execution
//!
//! This module checks if a destructive command can be safely reverted using git,
//! helping to prevent data loss by warning the user before irreversible changes.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::{debug, info, warn};

/// Pre-approved git commands that are always safe
const PRE_APPROVED_GIT_COMMANDS: &[&str] = &[
    "git status",
    "git diff",
    "git log",
    "git show",
    "git branch",
    "git tag",
    "git remote",
    "git config",
    "git help",
];

/// Commands that explicitly modify git history (dangerous)
const HISTORY_REWRITING_COMMANDS: &[&str] = &[
    "git rebase",
    "git reset --hard",
    "git reset --mixed",
    "git push --force",
    "git push -f",
    "git commit --amend",
    "git filter-branch",
];

/// Git Safety Checker
pub struct GitSafetyChecker {
    repo_path: PathBuf,
    preapproved_patterns: Vec<String>,
    ignored_repos: HashSet<String>,
}

impl GitSafetyChecker {
    /// Create a new GitSafetyChecker for the given repository
    pub fn new(repo_path: PathBuf) -> Self {
        Self {
            repo_path,
            preapproved_patterns: Vec::new(),
            ignored_repos: HashSet::new(),
        }
    }

    /// Add a pre-approved command pattern (supports simple substring matching)
    pub fn add_preapproved_pattern(&mut self, pattern: String) {
        self.preapproved_patterns.push(pattern);
    }

    /// Add a repository to ignore (no safety checks)
    pub fn add_ignored_repo(&mut self, repo_path: String) {
        self.ignored_repos.insert(repo_path);
    }

    /// Check if this repository should be ignored
    fn is_ignored(&self) -> bool {
        let repo_str = self.repo_path.to_string_lossy().to_string();
        self.ignored_repos.contains(&repo_str)
    }

    /// Check if a command can be safely reverted using git
    pub fn check_reversible(&self, command: &str) -> ReversibilityResult {
        // Skip check if repo is ignored
        if self.is_ignored() {
            debug!(
                "Repo {:?} is ignored, skipping git safety check",
                self.repo_path
            );
            return ReversibilityResult::Ignored;
        }

        // Check pre-approved patterns
        for pattern in &self.preapproved_patterns {
            if command.contains(pattern) {
                debug!(
                    "Command '{}' matches pre-approved pattern, skipping",
                    command
                );
                return ReversibilityResult::PreApproved;
            }
        }

        // Check pre-approved git commands
        for approved_cmd in PRE_APPROVED_GIT_COMMANDS {
            if command.starts_with(approved_cmd) {
                return ReversibilityResult::Safe;
            }
        }

        // Check for history rewriting commands (always dangerous)
        for dangerous_cmd in HISTORY_REWRITING_COMMANDS {
            if command.contains(dangerous_cmd) {
                return ReversibilityResult::DangerousHistory {
                    reason: format!("This command rewrites git history: {}", dangerous_cmd),
                    can_revert: false,
                };
            }
        }

        // Check if we're in a git repository
        if !self.is_git_repo() {
            debug!("Not in a git repository at {:?}", self.repo_path);
            return ReversibilityResult::NotInGitRepo;
        }

        // Check if there are uncommitted changes
        match self.check_uncommitted_changes() {
            Ok(has_changes) => {
                if has_changes {
                    // Analyze if the command affects tracked files
                    self.analyze_command_impact(command)
                } else {
                    // No uncommitted changes, check clean directory operations
                    ReversibilityResult::Safe
                }
            }
            Err(e) => {
                warn!("Failed to check uncommitted changes: {}", e);
                return ReversibilityResult::Unknown {
                    reason: format!("Could not check git status: {}", e),
                };
            }
        }
    }

    /// Check if current directory is a git repository
    fn is_git_repo(&self) -> bool {
        let git_dir = self.repo_path.join(".git");
        git_dir.exists() || self.run_git_command("rev-parse --git-dir").is_ok()
    }

    /// Check if there are uncommitted changes
    fn check_uncommitted_changes(&self) -> Result<bool> {
        let output = self
            .run_git_command("status --porcelain")
            .context("Failed to check git status")?;

        Ok(!output.trim().is_empty())
    }

    /// Analyze the impact of a command on the repository
    fn analyze_command_impact(&self, command: &str) -> ReversibilityResult {
        let command_lower = command.to_lowercase();

        // File operations that can be reverted with git
        if command_lower.contains("rm ") || command_lower.starts_with("rm ") {
            return ReversibilityResult::Reversible {
                reason: "File deletion can be reverted with 'git checkout -- <file>' or 'git restore <file>'".to_string(),
                revert_command: "git checkout -- <affected files>".to_string(),
                warning: Some("Files will be removed from the filesystem but remain in git history".to_string()),
            };
        }

        if command_lower.contains("mv ") || command_lower.starts_with("mv ") {
            return ReversibilityResult::Reversible {
                reason: "File moves can be reverted with 'git checkout -- <file>' or 'git mv'"
                    .to_string(),
                revert_command: "git checkout -- <original file>".to_string(),
                warning: None,
            };
        }

        if command_lower.starts_with("cat >") || command_lower.starts_with("echo >") {
            return ReversibilityResult::Reversible {
                reason: "File overwrites can be reverted with 'git checkout -- <file>'".to_string(),
                revert_command: "git checkout -- <file>".to_string(),
                warning: Some("Current changes will be lost".to_string()),
            };
        }

        if command_lower.contains("> /dev/null")
            || command_lower.contains("2>&1")
                && (command_lower.contains("> /dev/null") || command_lower.contains(" > "))
        {
            return ReversibilityResult::Reversible {
                reason: "Output redirection can be reverted with 'git checkout -- <file>'"
                    .to_string(),
                revert_command: "git checkout -- <file>".to_string(),
                warning: Some("File content will be replaced".to_string()),
            };
        }

        // Sed operations
        if command_lower.contains("sed -i") || command_lower.contains("sed --in-place") {
            return ReversibilityResult::Reversible {
                reason: "In-place edits can be reverted with 'git checkout -- <file>'".to_string(),
                revert_command: "git checkout -- <affected files>".to_string(),
                warning: Some("All matched lines will be modified".to_string()),
            };
        }

        // Non-tracked operations or unknown
        ReversibilityResult::Unknown {
            reason: "Command impact could not be determined".to_string(),
        }
    }

    /// Get a list of modified files
    pub fn get_modified_files(&self) -> Result<Vec<PathBuf>> {
        let output = self
            .run_git_command("diff --name-only")
            .context("Failed to get modified files")?;

        let files: Vec<PathBuf> = output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| self.repo_path.join(line.trim()))
            .collect();

        Ok(files)
    }

    /// Get a list of untracked files
    pub fn get_untracked_files(&self) -> Result<Vec<PathBuf>> {
        let output = self
            .run_git_command("ls-files --others --exclude-standard")
            .context("Failed to get untracked files")?;

        let files: Vec<PathBuf> = output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| self.repo_path.join(line.trim()))
            .collect();

        Ok(files)
    }

    /// Run a git command and return stdout
    fn run_git_command(&self, args: &str) -> Result<String> {
        let output = Command::new("git")
            .args(args.split_whitespace())
            .current_dir(&self.repo_path)
            .output()
            .context(format!("Failed to run git command: git {}", args))?;

        if !output.status.success() {
            return Err(anyhow!(
                "Git command failed: git {}\nstderr: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            ));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Check if a specific file is tracked by git
    pub fn is_tracked(&self, file_path: &Path) -> Result<bool> {
        let relative_path = if let Ok(p) = file_path.strip_prefix(&self.repo_path) {
            p.to_path_buf()
        } else if let Ok(abs) = file_path.canonicalize() {
            abs.strip_prefix(&self.repo_path)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|_| file_path.to_path_buf())
        } else {
            file_path.to_path_buf()
        };

        let output = self.run_git_command(&format!("ls-files \"{}\"", relative_path.display()))?;
        Ok(!output.trim().is_empty())
    }
}

/// Result of reversibility check
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ReversibilityResult {
    /// Command is safe (read-only or harmless)
    #[serde(rename = "safe")]
    Safe,

    /// Command can be reverted using git
    #[serde(rename = "reversible")]
    Reversible {
        reason: String,
        revert_command: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        warning: Option<String>,
    },

    /// Command rewrites git history (dangerous)
    #[serde(rename = "dangerous_history")]
    DangerousHistory { reason: String, can_revert: bool },

    /// Command is pre-approved (whitelisted)
    #[serde(rename = "pre_approved")]
    PreApproved,

    /// Repository is in ignore list
    #[serde(rename = "ignored")]
    Ignored,

    /// Not in a git repository
    #[serde(rename = "not_in_git_repo")]
    NotInGitRepo,

    /// Could not determine reversibility
    #[serde(rename = "unknown")]
    Unknown { reason: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pre_approved_commands() {
        let checker = GitSafetyChecker::new(PathBuf::from("/tmp"));

        assert_eq!(
            checker.check_reversible("git status"),
            ReversibilityResult::Safe
        );
        assert_eq!(
            checker.check_reversible("git diff"),
            ReversibilityResult::Safe
        );
        assert_eq!(
            checker.check_reversible("git log --oneline"),
            ReversibilityResult::Safe
        );
    }

    #[test]
    fn test_history_rewriting() {
        let checker = GitSafetyChecker::new(PathBuf::from("/tmp"));

        match checker.check_reversible("git reset --hard HEAD") {
            ReversibilityResult::DangerousHistory { .. } => (),
            _ => panic!("Expected DangerousHistory"),
        }

        match checker.check_reversible("git push --force origin main") {
            ReversibilityResult::DangerousHistory { .. } => (),
            _ => panic!("Expected DangerousHistory"),
        }
    }

    #[test]
    fn test_reversible_operations() {
        let checker = GitSafetyChecker::new(PathBuf::from("/tmp"));

        match checker.check_reversible("rm -rf /tmp/test") {
            ReversibilityResult::Reversible {
                ref revert_command, ..
            } => {
                assert!(revert_command.contains("checkout"));
            }
            _ => panic!("Expected Reversible"),
        }

        match checker.check_reversible("sed -i 's/foo/bar/g' test.txt") {
            ReversibilityResult::Reversible {
                ref revert_command, ..
            } => {
                assert!(revert_command.contains("checkout"));
            }
            _ => panic!("Expected Reversible"),
        }
    }

    #[test]
    fn test_preapproved_patterns() {
        let mut checker = GitSafetyChecker::new(PathBuf::from("/tmp"));
        checker.add_preapproved_pattern("echo test".to_string());

        assert_eq!(
            checker.check_reversible("echo test"),
            ReversibilityResult::PreApproved
        );
    }
}
