//! Review Command
//!
//! Provides code review feedback for recent changes or staged files.
//! Analyzes git diffs and provides actionable suggestions.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};

/// Review command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "review", about = "Review code changes and provide feedback")]
pub struct ReviewCommand {
    /// Review a specific commit (HEAD, hash, etc.)
    #[clap(short, long, value_name = "COMMIT")]
    pub commit: Option<String>,

    /// Review only staged changes
    #[clap(long)]
    pub staged_only: bool,

    /// Show detailed review with code quality analysis
    #[clap(short, long)]
    pub detailed: bool,

    /// Include unstaged changes in review
    #[clap(long)]
    pub include_unstaged: bool,
}

impl ReviewCommand {
    /// Create a new review command
    pub fn new() -> Self {
        Self {
            commit: None,
            staged_only: false,
            detailed: false,
            include_unstaged: false,
        }
    }

    /// Get diff from repository
    fn get_diff(repo: &git2::Repository, spec: &str) -> Result<String, CommandError> {
        let diff = match spec {
            "staged" => {
                // Get index tree
                let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
                let tree_oid = index.write_tree().map_err(|e| CommandError::GitError(e))?;
                let index_tree = repo.find_tree(tree_oid).map_err(|e| CommandError::GitError(e))?;
                
                // Get HEAD tree
                let head = repo.head().ok();
                if let Some(head) = head {
                    let head_oid = head.target().ok_or_else(|| 
                        CommandError::ExecutionFailed("HEAD is unborn".to_string())
                    )?;
                    let head_commit = repo.find_commit(head_oid).map_err(|e| CommandError::GitError(e))?;
                    let head_tree = head_commit.tree().map_err(|e| CommandError::GitError(e))?;
                    
                    repo.diff_tree_to_tree(Some(&head_tree), Some(&index_tree), None)
                        .map_err(|e| CommandError::GitError(e))?
                } else {
                    // First commit, diff from empty tree
                    repo.diff_tree_to_tree(None, Some(&index_tree), None)
                        .map_err(|e| CommandError::GitError(e))?
                }
            },
            "unstaged" => {
                // Compare index to working directory
                let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
                let tree_oid = index.write_tree().map_err(|e| CommandError::GitError(e))?;
                let index_tree = repo.find_tree(tree_oid).map_err(|e| CommandError::GitError(e))?;
                
                repo.diff_tree_to_workdir(Some(&index_tree), None)
                    .map_err(|e| CommandError::GitError(e))?
            },
            commit_ref => {
                // Get diff from specific commit
                let commit = repo.revparse_single(commit_ref)
                    .map_err(|e| CommandError::ExecutionFailed(format!("Invalid commit ref: {}", e)))?;
                let commit = commit.as_commit().ok_or_else(|| 
                    CommandError::ExecutionFailed("Not a commit".to_string())
                )?;
                let commit_tree = commit.tree().map_err(|e| CommandError::GitError(e))?;
                
                // Get HEAD tree
                let head = repo.head().ok();
                if let Some(head) = head {
                    let head_oid = head.target().ok_or_else(|| 
                        CommandError::ExecutionFailed("HEAD is unborn".to_string())
                    )?;
                    let head_commit = repo.find_commit(head_oid).map_err(|e| CommandError::GitError(e))?;
                    let head_tree = head_commit.tree().map_err(|e| CommandError::GitError(e))?;
                    
                    repo.diff_tree_to_tree(Some(&commit_tree), Some(&head_tree), None)
                        .map_err(|e| CommandError::GitError(e))?
                } else {
                    repo.diff_tree_to_tree(Some(&commit_tree), None, None)
                        .map_err(|e| CommandError::GitError(e))?
                }
            }
        };

        // Convert diff to string
        let mut diff_text = String::new();
        diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
            let origin = line.origin();
            if origin == ' ' || origin == '+' || origin == '-' {
                if let Ok(content) = std::str::from_utf8(line.content()) {
                    diff_text.push_str(content);
                }
            }
            true
        }).map_err(|e| CommandError::GitError(e))?;

        Ok(diff_text)
    }

    /// Analyze diff and generate review comments
    fn analyze_diff(diff: &str, detailed: bool) -> Vec<String> {
        let mut comments: Vec<String> = Vec::new();
        let lines: Vec<&str> = diff.lines().collect();

        // Basic metrics
        let additions = lines.iter().filter(|l| l.starts_with("+") && !l.starts_with("++")).count();
        let deletions = lines.iter().filter(|l| l.starts_with("-") && !l.starts_with("--")).count();
        let files_changed = lines.iter()
            .filter(|l| l.starts_with("+++ b/") || l.starts_with("--- a/"))
            .count() / 2;

        comments.push(format!("Changes overview:"));
        comments.push(format!("  Files changed: {}", files_changed));
        comments.push(format!("  Additions: +{}", additions));
        comments.push(format!("  Deletions: -{}", deletions));

        if detailed {
            // Detailed analysis
            let mut has_large_additions = false;
            let mut has_large_deletions = false;
            let mut has_test_changes = false;
            let mut has_doc_changes = false;

            for (i, line) in lines.iter().enumerate() {
                // Check for test file changes
                if line.contains("test") || line.contains("spec") {
                    has_test_changes = true;
                }
                
                // Check for documentation changes
                if line.ends_with(".md") || line.ends_with(".txt") || line.contains("README") {
                    has_doc_changes = true;
                }
                
                // Estimate large additions
                if line.starts_with("+") && line.len() > 200 {
                    has_large_additions = true;
                }

                // Estimate large deletions
                if line.starts_with("-") && line.len() > 200 {
                    has_large_deletions = true;
                }
            }

            comments.push(String::new());
            comments.push("Code Quality Assessment:".to_string());

            if additions > 500 {
                comments.push("  Warning: Large number of additions - consider splitting into smaller commits".to_string());
            }

            if deletions > 300 {
                comments.push("  Warning: Significant deletions - ensure removal is intended".to_string());
            }

            if has_large_additions {
                comments.push("  Info: Some additions may be large - consider extracting to functions/modules".to_string());
            }

            if has_test_changes {
                comments.push("  Good: Test files modified - ensure test coverage is maintained".to_string());
            } else if additions > 50 {
                comments.push("  Warning: No test changes detected - consider adding tests".to_string());
            }

            if has_doc_changes {
                comments.push("  Good: Documentation updated".to_string());
            } else if additions > 20 {
                comments.push("  Info: Consider updating documentation for new features".to_string());
            }

            // Check for potential issues
            let mut issues = Vec::new();

            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    let prev_line = lines[i - 1];
                    
                    // Detect TODO/FIXME/HACK comments
                    if line.contains("TODO") || line.contains("FIXME") || line.contains("HACK") {
                        issues.push(format!("Found {} comment", 
                            if line.contains("TODO") { "TODO" } 
                            else if line.contains("FIXME") { "FIXME" } 
                            else { "HACK" }
                        ));
                    }

                    // Detect console.log/debug statements
                    if line.contains("console.log") || line.contains("println!") || line.contains("print!") {
                        if line.starts_with("+") {
                            issues.push("Debug/println statement found in new code".to_string());
                        }
                    }

                    // Detect commented-out code
                    if line.starts_with("//") || line.starts_with("#") {
                        if prev_line.starts_with("+") {
                            issues.push("Potential commented-out code detected".to_string());
                        }
                    }
                }
            }

            if !issues.is_empty() {
                comments.push(String::new());
                comments.push("Issues Found:".to_string());
                for issue in issues {
                    comments.push(format!("  - {}", issue));
                }
            }
        }

        // Overall assessment
        comments.push(String::new());
        let total_changes = additions + deletions;
        if total_changes == 0 {
            comments.push("Overall: No changes detected in the specified scope".to_string());
        } else if total_changes < 50 {
            comments.push("Overall: Good - Small, focused changes - good for review".to_string());
        } else if total_changes < 200 {
            comments.push("Overall: Info - Moderate changes - review carefully".to_string());
        } else {
            comments.push("Overall: Warning - Large changes - consider splitting into multiple commits".to_string());
        }

        comments
    }
}

impl Default for ReviewCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for ReviewCommand {
    fn name(&self) -> &'static str {
        "review"
    }

    fn description(&self) -> &'static str {
        "Review code changes and provide feedback"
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

        // Determine what to review
        let review_scope = if let Some(commit) = &self.commit {
            format!("commit {}", commit)
        } else if self.staged_only {
            "staged changes".to_string()
        } else if self.include_unstaged {
            "staged + unstaged changes".to_string()
        } else {
            "staged changes".to_string()
        };

        // Get diffs
        let mut diffs = Vec::new();
        
        if let Some(commit) = &self.commit {
            diffs.push(("Commit".to_string(), Self::get_diff(&repo, commit)?));
        }
        
        if self.commit.is_none() || self.include_unstaged {
            if let Ok(staged_diff) = Self::get_diff(&repo, "staged") {
                if !staged_diff.is_empty() {
                    diffs.push(("Staged".to_string(), staged_diff));
                }
            }
        }

        if self.include_unstaged {
            if let Ok(unstaged_diff) = Self::get_diff(&repo, "unstaged") {
                if !unstaged_diff.is_empty() {
                    diffs.push(("Unstaged".to_string(), unstaged_diff));
                }
            }
        }

        if diffs.is_empty() {
            return Ok(CommandResult::partial(
                "No changes to review",
                vec![
                    "Stage some files to review: git add <files>".to_string(),
                    "Review a specific commit: claude review HEAD".to_string(),
                    "Include unstaged changes: claude review --include-unstaged".to_string(),
                ],
            ));
        }

        // Generate review comments
        let mut all_comments = vec![format!("Code Review: {}", review_scope)];
        all_comments.push(String::new());

        for (name, diff) in &diffs {
            all_comments.push(format!("{} Changes:", name));
            let diff_comments = Self::analyze_diff(diff, self.detailed);
            all_comments.extend(diff_comments);
            all_comments.push(String::new());
        }

        // Remove trailing empty lines
        while all_comments.last().map_or(false, |s| s.is_empty()) {
            all_comments.pop();
        }

        let message = all_comments.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            serde_json::json!({
                "scope": review_scope,
                "diffs_count": diffs.len(),
                "detailed": self.detailed,
                "files": diffs.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            }),
        ))
    }

    fn input_schema(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "type": "object",
            "properties": {
                "commit": {
                    "type": "string",
                    "description": "Review a specific commit (HEAD, hash, etc.)"
                },
                "staged_only": {
                    "type": "boolean",
                    "description": "Review only staged changes"
                },
                "detailed": {
                    "type": "boolean",
                    "description": "Show detailed review with code quality analysis"
                },
                "include_unstaged": {
                    "type": "boolean",
                    "description": "Include unstaged changes in review"
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_review_basic() {
        let cmd = ReviewCommand::new();
        assert_eq!(cmd.name(), "review");
        assert_eq!(cmd.description(), "Review code changes and provide feedback");
    }

    #[test]
    fn test_review_builders() {
        let cmd = ReviewCommand::new()
            .commit("HEAD")
            .staged_only()
            .detailed()
            .include_unstaged();

        assert!(cmd.commit.is_some());
        assert!(cmd.staged_only);
        assert!(cmd.detailed);
        assert!(cmd.include_unstaged);
    }

    #[test]
    fn test_analyze_diff_basic() {
        let diff = r#"diff --git a/src/main.rs b/src/main.rs
index 1234567..abcdefg 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,4 @@
 fn main() {
     println!("Hello");
+    println!("World");
 }
"#;
        let comments = ReviewCommand::analyze_diff(diff, false);
        assert!(comments.len() > 0);
        assert!(comments[0].contains("Changes overview"));
    }

    #[test]
    fn test_analyze_diff_detailed() {
        let diff = r#"diff --git a/src/test.rs b/src/test.rs
new file mode 100644
index 0000000..1234567
--- /dev/null
+++ b/src/test.rs
@@ -0,0 +1,10 @@
+fn test_something() {
+    // TODO: Implement this
+    println!("{}", value);
+}
"#;
        let comments = ReviewCommand::analyze_diff(diff, true);
        assert!(comments.iter().any(|c| c.contains("Test")));
        assert!(comments.iter().any(|c| c.contains("TODO")));
    }
}
