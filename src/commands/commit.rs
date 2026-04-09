//! Commit Command
//!
//! Git commit workflow automation with AI assistance.
//! Stages files, generates commit messages, and creates commits.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::Path;
use git2::Repository;

/// Commit command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "commit", about = "Stage files and create a commit")]
pub struct CommitCommand {
    /// Commit message (auto-generated if not provided)
    #[clap(short, long)]
    pub message: Option<String>,

    /// Amend the previous commit
    #[clap(long)]
    pub amend: bool,

    /// Allow empty commits
    #[clap(long)]
    pub allow_empty: bool,

    /// Preview without creating commit
    #[clap(long)]
    pub dry_run: bool,

    /// Stage all modified files
    #[clap(short, long)]
    pub all: bool,

    /// Files to stage
    #[clap(value_name = "FILE")]
    pub stage_files: Vec<String>,
}

impl CommitCommand {
    pub fn new() -> Self {
        Self {
            message: None,
            amend: false,
            allow_empty: false,
            dry_run: false,
            all: false,
            stage_files: Vec::new(),
        }
    }
    
    fn stage(&self, repo: &Repository, files: &[String]) -> Result<(), CommandError> {
        let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
        for path in files {
            let path_str = path.trim_matches('/');
            index.add_path(Path::new(path_str))
                .map_err(|e| CommandError::ExecutionFailed(format!("Failed to stage {}: {}", path, e)))?;
        }
        index.write().map_err(|e| CommandError::GitError(e))?;
        Ok(())
    }
    
    fn stage_all(&self, repo: &Repository) -> Result<(), CommandError> {
        let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
        let statuses = repo.statuses(None).map_err(|e| CommandError::GitError(e))?;
        for entry in statuses.iter() {
            if let Some(path) = entry.path() {
                if entry.status() != git2::Status::CURRENT {
                    index.add_path(Path::new(path))
                        .map_err(|e| CommandError::ExecutionFailed(format!("Failed to stage {}: {}", path, e)))?;
                }
            }
        }
        index.write().map_err(|e| CommandError::GitError(e))?;
        Ok(())
    }
    
    fn get_staged_files(repo: &Repository) -> Result<Vec<String>, CommandError> {
        let index = repo.index().map_err(|e| CommandError::GitError(e))?;
        let mut files = Vec::new();
        for entry in index.iter() {
            let path = std::str::from_utf8(&entry.path)
                .unwrap_or("<invalid utf8>")
                .to_string();
            files.push(path);
        }
        Ok(files)
    }
    
    fn get_diff(repo: &Repository) -> Result<String, CommandError> {
        let head = repo.head().map_err(|e| CommandError::GitError(e))?;
        let head_oid = head.target().ok_or_else(|| 
            CommandError::ExecutionFailed("HEAD is unborn".to_string()))?;
        let head_commit = repo.find_commit(head_oid).map_err(|e| CommandError::GitError(e))?;
        let tree = head_commit.tree().map_err(|e| CommandError::GitError(e))?;
        
        let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
        let tree_oid = index.write_tree().map_err(|e| CommandError::GitError(e))?;
        let index_tree = repo.find_tree(tree_oid).map_err(|e| CommandError::GitError(e))?;
        
        let diff = repo.diff_tree_to_tree(Some(&tree), Some(&index_tree), None)
            .map_err(|e| CommandError::GitError(e))?;
        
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
    
    fn generate_commit_message(diff: &str) -> String {
        let lines: Vec<&str> = diff.lines().collect();
        let mut additions = 0;
        let mut deletions = 0;
        let mut files_changed = std::collections::HashSet::new();
        
        for (i, line) in lines.iter().enumerate() {
            if i > 0 && lines[i - 1].starts_with("+++ ") {
                let file_path = line.trim_start_matches("+++ b/");
                files_changed.insert(file_path.to_string());
            }
            if line.starts_with("+") && !line.starts_with("++") {
                additions += 1;
            } else if line.starts_with("-") && !line.starts_with("--") {
                deletions += 1;
            }
        }
        
        let scope = if files_changed.len() == 1 {
            files_changed.iter().next().unwrap().clone()
        } else {
            "multiple".to_string()
        };
        
        let summary = if additions > 0 && deletions > 0 {
            format!("Update {} (+{}, -{})", scope, additions, deletions)
        } else if additions > 0 {
            format!("Add {} (+{})", scope, additions)
        } else if deletions > 0 {
            format!("Remove {} (-{})", scope, deletions)
        } else {
            format!("Update {}", scope)
        };
        
        format!("{}\n\nGenerated automatically by claude-rs", summary)
    }
    
    fn create_commit(&self, repo: &Repository, message: &str) -> Result<git2::Oid, CommandError> {
        let mut index = repo.index().map_err(|e| CommandError::GitError(e))?;
        let tree_oid = index.write_tree().map_err(|e| CommandError::GitError(e))?;
        let tree = repo.find_tree(tree_oid).map_err(|e| CommandError::GitError(e))?;
        
        let signature = repo.signature()
            .or_else(|_| git2::Signature::now("claude-rs", "claude@rust"))
            .map_err(|e| CommandError::GitError(e))?;
        
        if self.amend {
            let head = repo.head().map_err(|e| CommandError::GitError(e))?;
            let head_commit = head.peel_to_commit().map_err(|e| CommandError::GitError(e))?;
            let parent_commit_id = head_commit.parents().next()
                .ok_or_else(|| CommandError::ExecutionFailed("Cannot amend root commit".to_string()))?;
            Ok(repo.commit(
                Some("HEAD"),
                &signature,
                &signature,
                message,
                &tree,
                &[&parent_commit_id],
            ).map_err(|e| CommandError::GitError(e))?)
        } else {
            let head_oid = match repo.head() {
                Ok(head) => head.target(),
                Err(_) => None,
            };
            
            if let Some(oid) = head_oid {
                let parent_commit = repo.find_commit(oid).map_err(|e| CommandError::GitError(e))?;
                Ok(repo.commit(
                    Some("HEAD"),
                    &signature,
                    &signature,
                    message,
                    &tree,
                    &[&parent_commit],
                ).map_err(|e| CommandError::GitError(e))?)
            } else {
                Ok(repo.commit(
                    Some("HEAD"),
                    &signature,
                    &signature,
                    message,
                    &tree,
                    &[],
                ).map_err(|e| CommandError::GitError(e))?)
            }
        }
    }
}

impl Default for CommitCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for CommitCommand {
    fn name(&self) -> &'static str {
        "commit"
    }
    
    fn description(&self) -> &'static str {
        "Stage files and create a commit"
    }
    
    fn category(&self) -> CommandCategory {
        CommandCategory::Git
    }
    
    fn requires_git(&self) -> bool {
        true
    }
    
    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        if !ctx.in_git_repo() {
            return Err(CommandError::ExecutionFailed("Not in a git repository".to_string()));
        }
        
        let git_repo_path = ctx.git_repo_path.as_ref().unwrap();
        let repo = Repository::open(git_repo_path).map_err(|e| CommandError::GitError(e))?;
        
        if self.all {
            self.stage_all(&repo)?;
        } else if !self.stage_files.is_empty() {
            self.stage(&repo, &self.stage_files)?;
        }
        
        let staged_files = Self::get_staged_files(&repo)?;
        
        if staged_files.is_empty() && !self.allow_empty {
            return Ok(CommandResult::partial(
                "No files staged for commit".to_string(),
                vec![
                    "Use --all to stage all modified files".to_string(),
                    "Specify files as arguments: claude commit <file1> <file2>".to_string(),
                    "Use --allow-empty to create an empty commit".to_string(),
                ],
            ));
        }
        
        let message = self.message.clone().unwrap_or_else(|| {
            let diff = Self::get_diff(&repo).unwrap_or_default();
            Self::generate_commit_message(&diff)
        });
        
        if self.amend && !ctx.dry_run && !ctx.auto_confirm {
            return Ok(CommandResult::partial(
                "Commit amend requires manual confirmation".to_string(),
                vec![
                    "Amending rewrites git history and may not be safe to push".to_string(),
                    "Use --auto-confirm to proceed automatically".to_string(),
                    "Use --dry-run to preview the commit".to_string(),
                ],
            ));
        }
        
        if ctx.dry_run {
            return Ok(CommandResult::partial(
                format!("Dry run - would create commit: {}", self.message.as_deref().unwrap_or("auto-generated")),
                vec![],
            ));
        }
        
        let commit_oid = self.create_commit(&repo, &message)?;
        let commit = repo.find_commit(commit_oid).map_err(|e| CommandError::GitError(e))?;
        let commit_id = commit.id().to_string();
        
        let msg = if self.amend {
            format!("Amended commit {}", commit_id)
        } else {
            format!("Created commit {}", commit_id)
        };
        
        Ok(CommandResult::success(msg))
    }
}
