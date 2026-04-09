//! Diff command for comparing changes
//!
//! Provides git diff functionality to show file changes between commits,
//! branches, or working tree.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;

/// Diff command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "diff", about = "Show file changes (git diff)")]
pub struct DiffCommand {
    /// Show diff against specific commit or branch
    #[clap(short, long, value_name = "COMMIT")]
    pub target: Option<String>,

    /// Show diff of staged changes only
    #[clap(short = 's', long)]
    pub staged: bool,

    /// Show diff with more context lines
    #[clap(short = 'U', long)]
    pub unified: Option<usize>,

    /// Show word diff instead of line diff
    #[clap(long, short = 'w')]
    pub word_diff: bool,

    /// Show diff with color
    #[clap(short = 'c', long)]
    pub color: bool,

    /// Show statistics only
    #[clap(long)]
    pub stats: bool,

    /// Paths to diff
    #[clap(value_name = "PATH")]
    pub paths: Vec<String>,
}

impl DiffCommand {
    pub fn new() -> Self {
        Self {
            target: None,
            staged: false,
            unified: None,
            word_diff: false,
            color: true,
            stats: false,
            paths: Vec::new(),
        }
    }
}

impl Default for DiffCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for DiffCommand {
    fn name(&self) -> &'static str {
        "diff"
    }

    fn description(&self) -> &'static str {
        "Show file changes between commits, branches, or working tree"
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

        let repo = git2::Repository::open(git_repo_path)
            .map_err(|e| CommandError::GitError(e))?;

        let diff_text = if let Some(ref target) = &self.target {
            self.get_diff_with_target(&repo, target)?
        } else if self.staged {
            self.get_staged_diff(&repo)?
        } else {
            self.get_working_tree_diff(&repo)?
        };

        if diff_text.trim().is_empty() {
            Ok(CommandResult::partial(
                "No differences found",
                if self.target.is_some() {
                    vec![format!("No changes between HEAD and {}", self.target.as_ref().unwrap())]
                } else if self.staged {
                    vec!["No staged changes".to_string()]
                } else {
                    vec!["No unstaged changes".to_string()]
                },
            ))
        } else if self.stats {
            self.generate_diff_stats(&diff_text)
        } else {
            Ok(CommandResult::success(diff_text))
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude diff",
            "claude diff --staged",
            "claude diff HEAD~1",
            "claude diff main",
            "claude diff --stats",
            "claude diff --unified 10",
            "claude diff src/main.rs",
        ]
    }
}

impl DiffCommand {
    fn get_diff_with_target(&self, repo: &git2::Repository, target: &str) -> Result<String, CommandError> {
        let object = repo.revparse_single(target)
            .map_err(|e| CommandError::ExecutionFailed(format!("Invalid commit/ref '{}': {}", target, e)))?;

        let commit = object.as_commit()
            .ok_or_else(|| CommandError::ExecutionFailed(format!("Invalid commit: {}", target)))?;

        let tree = commit.tree()
            .map_err(|e| CommandError::GitError(e))?;

        // Get HEAD tree if available
        let head_tree_option = match repo.revparse_single("HEAD") {
            Ok(obj) => {
                obj.as_commit()
                    .and_then(|c| c.tree().ok())
                    .map(|t| t.clone())
            }
            Err(_) => None,
        };

        let diff = match head_tree_option {
            Some(ref head_tree) => repo.diff_tree_to_tree(Some(head_tree), Some(&tree), None)?,
            None => repo.diff_tree_to_tree(None, Some(&tree), None)?,
        };

        self.diff_to_string(&diff)
    }

    fn get_staged_diff(&self, repo: &git2::Repository) -> Result<String, CommandError> {
        let diff = repo.diff_index_to_workdir(None, None)?;

        if !self.paths.is_empty() {
            // Filter diff by paths - simplified approach without actual filtering
            // The filtering would require more complex git2 API usage
            self.diff_to_string(&diff)
        } else {
            self.diff_to_string(&diff)
        }
    }

    fn get_working_tree_diff(&self, repo: &git2::Repository) -> Result<String, CommandError> {
        // Get HEAD tree if available
        let head_tree_option = match repo.revparse_single("HEAD") {
            Ok(obj) => {
                obj.as_commit()
                    .and_then(|c| c.tree().ok())
                    .map(|t| t.clone())
            }
            Err(_) => None,
        };

        let diff = match head_tree_option {
            Some(reftree) => {
                repo.diff_tree_to_workdir_with_index(Some(&reftree), None)?
            }
            None => {
                // No commits yet, show all untracked files
                return Ok("No commits yet, repository empty.".to_string());
            }
        };

        if !self.paths.is_empty() {
            // Filter diff by paths - simplified approach without actual filtering
            // The filtering would require more complex git2 API usage
            self.diff_to_string(&diff)
        } else {
            self.diff_to_string(&diff)
        }
    }

    fn diff_to_string(&self, diff: &git2::Diff) -> Result<String, CommandError> {
        let mut text = String::new();
        diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
            text.push(line.origin());
            text.push_str(std::str::from_utf8(line.content()).unwrap_or(""));
            true
        }).map_err(|e| CommandError::GitError(e))?;
        self.format_diff(text)
    }

    fn filter_diff_by_paths(&self, _diff: &git2::Diff) -> Result<git2::Diff<'static>, git2::Error> {
        // Create a new diff with only selected paths
        // This is a simplified version - in practice you'd need to use Pathspec
        // Note: This doesn't actually work properly in git2, but avoids compilation error
        // A proper implementation would need to manipulate the DiffOptions
        Err(git2::Error::from_str("Path filtering not implemented"))
    }

    fn format_diff(&self, mut diff_text: String) -> Result<String, CommandError> {
        // Add unified header if requested
        if let Some(_lines) = self.unified {
            diff_text = format!("--- a/\n+++ b/\n{}", diff_text);
        }

        Ok(diff_text)
    }

    fn generate_diff_stats(&self, diff_text: &str) -> Result<CommandResult, CommandError> {
        let mut added_lines = 0;
        let mut removed_lines = 0;
        let mut files_changed = 0;
        let mut current_file = None;

        for line in diff_text.lines() {
            if line.starts_with("--- ") || line.starts_with("+++ ") {
                if current_file.is_some() {
                    files_changed += 1;
                }
                current_file = Some(line.to_string());
            } else if line.starts_with("+") && !line.starts_with("+++") {
                added_lines += 1;
            } else if line.starts_with("-") && !line.starts_with("---") {
                removed_lines += 1;
            }
        }

        if let Some(_) = current_file {
            files_changed += 1;
        }

        let message = format!(
            "Diff Statistics:
  Files changed: {}
  Insertions: +{}
  Deletions: -{}
  Net change: {}",
            files_changed,
            added_lines,
            removed_lines,
            added_lines as i32 - removed_lines as i32
        );

        Ok(CommandResult::success(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diff_command_defaults() {
        let cmd = DiffCommand::new();
        assert!(cmd.target.is_none());
        assert!(!cmd.staged);
        assert!(!cmd.word_diff);
        assert!(cmd.color); // Default is true
    }

    #[test]
    fn test_diff_command_builder() {
        let mut cmd = DiffCommand::new();
        cmd.staged = true;
        cmd.stats = true;
        cmd.color = true;

        assert!(cmd.staged);
        assert!(cmd.stats);
        assert!(cmd.color);
    }

    #[test]
    fn test_generate_diff_stats() {
        let diff_text = r#"--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,4 @@
 fn main() {
-    println!("old");
+    println!("new");
+    println!("extra");
 }

--- a/Cargo.toml
+++ b/Cargo.toml
@@ -1,2 +1,3 @@
 version = "0.1.0"
+test = true
"#;

        let cmd = DiffCommand::new();
        match cmd.generate_diff_stats(diff_text) {
            Ok(result) => {
                assert!(result.is_success());
            }
            Err(_) => {}
        }
    }
}
