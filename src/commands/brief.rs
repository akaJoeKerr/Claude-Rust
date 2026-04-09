//! Brief Command
//!
//! Provides a project overview and status summary.
//! Shows key metrics including file counts, LOC, git status, and pending tasks.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;
use std::collections::HashMap;
use serde::{Serialize, Deserialize};

/// Brief command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "brief", about = "Show project overview and status summary")]
pub struct BriefCommand {
    /// Show detailed statistics (LOC, files by language)
    #[clap(short, long)]
    pub show_stats: bool,

    /// Show recent git activity
    #[clap(short, long)]
    pub show_recent: bool,

    /// Include untracked files in git status
    #[clap(long)]
    pub include_untracked: bool,
}

impl BriefCommand {
    /// Create a new brief command
    pub fn new() -> Self {
        Self {
            show_stats: false,
            show_recent: false,
            include_untracked: false,
        }
    }

    /// Count lines of code in a directory
    fn count_loc(path: &Path) -> LocStats {
        let mut total_files = 0;
        let mut total_lines = 0;
        let mut extensions: HashMap<String, usize> = HashMap::new();
        let mut largest_files: Vec<(String, usize)> = Vec::new();

        // File extensions to count
        let code_extensions = [
            "rs", "js", "ts", "py", "java", "c", "cpp", "h", "hpp",
            "go", "rb", "php", "cs", "swift", "kt", "scala", "rust",
            "jsx", "tsx", "vue", "svelte"
        ];

        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let entry_path = entry.path();
                
                if entry_path.is_dir() {
                    // Skip hidden directories and common non-source directories
                    let file_name_str = entry.file_name(); let file_name = file_name_str.to_string_lossy();
                    if file_name.starts_with('.') 
                        || file_name == "target" 
                        || file_name == "node_modules"
                        || file_name == "dist"
                        || file_name == "build" {
                        continue;
                    }
                    
                    let sub_stats = Self::count_loc(&entry_path);
                    total_files += sub_stats.files;
                    total_lines += sub_stats.lines;
                    for (ext, count) in sub_stats.by_extension {
                        *extensions.entry(ext).or_insert(0) += count;
                    }
                } else if entry_path.is_file() {
                    let file_name_str = entry.file_name(); let file_name = file_name_str.to_string_lossy();
                    if let Some(ext) = file_name.rsplit('.').next() {
                        if code_extensions.contains(&ext) {
                            if let Ok(content) = std::fs::read_to_string(&entry_path) {
                                let lines = content.lines().count();
                                
                                total_files += 1;
                                total_lines += lines;
                                
                                *extensions.entry(ext.to_string()).or_insert(0) += lines;
                                
                                // Track largest files
                                largest_files.push((file_name.to_string(), lines));
                                largest_files.sort_by(|a, b| b.1.cmp(&a.1));
                                largest_files.truncate(5);
                            }
                        }
                    }
                }
            }
        }

        LocStats {
            files: total_files,
            lines: total_lines,
            by_extension: extensions,
            largest_files,
        }
    }

    /// Get git repository status
    fn get_git_status(git_repo_path: Option<&std::path::PathBuf>) -> Option<GitStatus> {
        git_repo_path.and_then(|path| {
            git2::Repository::open(path).ok().map(|repo| {
                let head = repo.head().ok();
                let branch = head.as_ref().and_then(|h| h.shorthand()).map(|s| s.to_string());
                
                let mut index = repo.index().ok();
                let staged_count = index.as_ref().map(|i| i.iter().count()).unwrap_or(0);
                
                let statuses = repo.statuses(None).ok();
                let modified_count = statuses.as_ref()
                    .map(|s| s.iter().filter(|e| 
                        e.status().contains(git2::Status::WT_MODIFIED)
                    ).count())
                    .unwrap_or(0);
                
                let untracked_count = statuses.as_ref()
                    .map(|s| s.iter().filter(|e| 
                        e.status().contains(git2::Status::WT_NEW)
                    ).count())
                    .unwrap_or(0);
                
                GitStatus {
                    branch,
                    staged: staged_count,
                    modified: modified_count,
                    untracked: untracked_count,
                }
            })
        })
    }

    /// Get recent git commits
    fn get_recent_commits(git_repo_path: Option<&std::path::PathBuf>) -> Vec<RecentCommit> {
        let mut commits = Vec::new();
        
        if let Some(path) = git_repo_path {
            if let Ok(repo) = git2::Repository::open(path) {
                if let Ok(head) = repo.head() {
                    let oid = head.target();
                    if let Some(oid) = oid {
                        if let Ok(mut revwalk) = repo.revwalk() {
                            let _ = revwalk.push(oid);
                            
                            for commit_oid in revwalk.take(5) {
                                if let Ok(commit_oid) = commit_oid {
                                    if let Ok(commit) = repo.find_commit(commit_oid) {
                                        let message = commit.summary().unwrap_or("").to_string();
                                        let time = commit.time().seconds();
                                        commits.push(RecentCommit {
                                            id: commit.id().to_string().chars().take(8).collect(),
                                            message,
                                            time,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        
        commits
    }
}

impl Default for BriefCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for BriefCommand {
    fn name(&self) -> &'static str {
        "brief"
    }

    fn description(&self) -> &'static str {
        "Show project overview and status summary"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    fn requires_git(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        // Get current directory or workspace
        let current_dir = std::env::current_dir()
            .map_err(|e| CommandError::ExecutionFailed(format!("Failed to get current directory: {}", e)))?;
        
        let workspace_path = ctx.git_repo_path.as_ref().unwrap_or(&current_dir);

        // Build output sections
        let mut sections = Vec::new();

        // Project name
        let project_name = workspace_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Project");
        
        sections.push(format!("?? Project: {}", project_name));
        sections.push(format!("   Path: {}", workspace_path.display()));
        sections.push(String::new());

        // Git status
        if let Some(git_status) = Self::get_git_status(ctx.git_repo_path.as_ref()) {
            sections.push("?? Git Status:".to_string());
            if let Some(branch) = git_status.branch {
                sections.push(format!("   Branch: {}", branch));
            } else {
                sections.push("   Branch: (no commits yet)".to_string());
            }
            sections.push(format!("   Staged: {}", git_status.staged));
            sections.push(format!("   Modified: {}", git_status.modified));
            if self.include_untracked {
                sections.push(format!("   Untracked: {}", git_status.untracked));
            }
            sections.push(String::new());
        }

        // Statistics if requested
        if self.show_stats {
            let stats = Self::count_loc(workspace_path);
            
            sections.push("?? Statistics:".to_string());
            sections.push(format!("   Files: {}", stats.files));
            sections.push(format!("   Total Lines of Code: {}", stats.lines));
            
            if !stats.by_extension.is_empty() {
                sections.push(String::new());
                sections.push("   By Language:".to_string());
                let mut exts: Vec<_> = stats.by_extension.iter().collect();
                exts.sort_by(|a, b| b.1.cmp(a.1));
                for (ext, lines) in exts.iter().take(5) {
                    let percentage = ((**lines as f64 / stats.lines as f64) * 100.0).round() as usize;
                    sections.push(format!("      {}: {} lines ({}%)", ext, lines, percentage));
                }
            }
            
            if !stats.largest_files.is_empty() {
                sections.push(String::new());
                sections.push("   Largest Files:".to_string());
                for (file, lines) in &stats.largest_files {
                    sections.push(format!("      {}: {} lines", file, lines));
                }
            }
            
            sections.push(String::new());
        }

        // Recent activity if requested
        if self.show_recent {
            let commits = Self::get_recent_commits(ctx.git_repo_path.as_ref());
            
            if !commits.is_empty() {
                sections.push("?? Recent Activity:".to_string());
                for commit in commits {
                    let time_ago = if commit.time > 0 {
                        format!("{}h ago", (commit.time / 3600))
                    } else {
                        "recently".to_string()
                    };
                    sections.push(format!("   [{}] {} - {}", 
                        commit.id, time_ago, commit.message));
                }
                sections.push(String::new());
            }
        }

        // Quick action suggestions
        let mut suggestions = Vec::new();
        
        if let Some(git_status) = Self::get_git_status(ctx.git_repo_path.as_ref()) {
            if git_status.staged > 0 {
                suggestions.push("Ready to commit: claude commit".to_string());
            }
            if git_status.modified > 0 {
                suggestions.push("Review changes: claude review".to_string());
            }
        }
        
        if !suggestions.is_empty() {
            sections.push("?? Quick Actions:".to_string());
            for suggestion in suggestions {
                sections.push(format!("   {}", suggestion));
            }
            sections.push(String::new());
        }

        // Remove trailing empty lines
        while sections.last().map_or(false, |s| s.is_empty()) {
            sections.pop();
        }

        let summary = sections.join("\n");

        let git_status_data = Self::get_git_status(ctx.git_repo_path.as_ref());
        let git_status_json = if let Some(gs) = git_status_data {
            Some(serde_json::to_value(gs).ok())
        } else {
            None
        };

        Ok(CommandResult::success_with_data(
            summary,
            serde_json::json!({
                "project_name": project_name,
                "path": workspace_path.display().to_string(),
                "git_status": git_status_json,
            }),
        ))
    }

    fn input_schema(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "type": "object",
            "properties": {
                "show_stats": {
                    "type": "boolean",
                    "description": "Show detailed statistics (LOC, files by language)"
                },
                "show_recent": {
                    "type": "boolean",
                    "description": "Show recent git activity"
                },
                "include_untracked": {
                    "type": "boolean",
                    "description": "Include untracked files in git status"
                }
            }
        }))
    }
}

/// Lines of code statistics
#[derive(Debug, Clone)]
struct LocStats {
    files: usize,
    lines: usize,
    by_extension: HashMap<String, usize>,
    largest_files: Vec<(String, usize)>,
}

/// Git repository status
#[derive(Debug, Clone, Serialize, Deserialize)]
struct GitStatus {
    branch: Option<String>,
    staged: usize,
    modified: usize,
    untracked: usize,
}

/// Recent commit information
#[derive(Debug, Clone)]
struct RecentCommit {
    id: String,
    message: String,
    time: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_brief_basic() {
        let cmd = BriefCommand::new();
        assert_eq!(cmd.name(), "brief");
        assert_eq!(cmd.description(), "Show project overview and status summary");
    }

    #[test]
    fn test_brief_builders() {
        let cmd = BriefCommand::new()
            .show_stats()
            .show_recent()
            .include_untracked();

        assert!(cmd.show_stats);
        assert!(cmd.show_recent);
        assert!(cmd.include_untracked);
    }

    #[test]
    fn test_count_loc() {
        let temp_dir = std::env::temp_dir().join("brief_test");
        let _ = std::fs::create_dir_all(&temp_dir);
        
        let test_file = temp_dir.join("test.rust");
        std::fs::write(&test_file, "fn main() {\n    println!(\"Hello\");\n}").ok();
        
        let stats = BriefCommand::count_loc(&temp_dir);
        assert!(stats.files >= 1);
        assert!(stats.lines >= 3);
        
        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
