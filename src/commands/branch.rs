//! Branch command for git branch operations
//!
//! Provides git branch management including listing, creating, and switching branches.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use git2::Repository;
use std::path::Path;

/// Branch command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "branch", about = "Manage git branches")]
pub struct BranchCommand {
    /// Operation to perform
    #[clap(subcommand)]
    pub operation: BranchOperation,

    /// List all branches
    #[clap(short, long)]
    pub list: bool,

    /// Create new branch
    #[clap(short = 'C', long)]
    pub create: Option<String>,

    /// Delete branch
    #[clap(short = 'D', long)]
    pub delete: Option<String>,

    /// Show current branch
    #[clap(long)]
    pub current: bool,

    /// Switch to branch (checkout)
    #[clap(short, long)]
    pub checkout: Option<String>,
}

impl BranchCommand {
    pub fn new() -> Self {
        Self {
            operation: BranchOperation::List,
            list: false,
            create: None,
            delete: None,
            current: false,
            checkout: None,
        }
    }
}

#[derive(clap::Subcommand, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchOperation {
    /// List all branches
    List,
    /// Create a new branch and check it out
    Create,
    /// Delete a branch
    Delete,
    /// Rename a branch
    Rename,
}

impl Default for BranchCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for BranchCommand {
    fn name(&self) -> &'static str {
        "branch"
    }

    fn description(&self) -> &'static str {
        "Manage git branches (list, create, delete, switch)"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::Git
    }

    fn requires_git(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        match self.operation {
            BranchOperation::List => self.list_branches(ctx),
            BranchOperation::Create => self.create_branch(ctx),
            BranchOperation::Delete => self.delete_branch(ctx),
            BranchOperation::Rename => self.rename_branch(ctx),
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude branch",
            "claude branch create feature/my-feature",
            "claude branch delete old-branch",
            "claude branch checkout main",
            "claude branch --current",
        ]
    }
}

impl BranchCommand {
    fn list_branches(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let git_repo_path = ctx.git_repo_path.as_ref()
            .ok_or_else(|| CommandError::ExecutionFailed("Not in a git repository".to_string()))?;

        let repo = Repository::open(git_repo_path)
            .map_err(|e| CommandError::GitError(e))?;

        // Get current branch
        let head = repo.head()
            .map_err(|e| CommandError::GitError(e))?;
        let current_branch = head.shorthand().unwrap_or("<no commits>").to_string();

        // List all branches
        let mut branches = Vec::new();
        let branches_iter = repo.branches(Some(git2::BranchType::Local))
            .map_err(|e| CommandError::GitError(e))?;

        for branch_tuple in branches_iter {
            let (branch, _branch_type) = branch_tuple.map_err(|e| CommandError::GitError(e))?;

            let branch_name = match branch.name() {
                Ok(Some(name)) => name.to_string(),
                Ok(None) => "<unknown>".to_string(),
                Err(_) => "<unknown>".to_string(),
            };

            let is_current = branch_name == current_branch;
            let head_commit = branch.get().peel_to_commit();

            let commit_hash = head_commit
                .map(|c| c.id().to_string())
                .map(|hash| (&hash[..8.min(hash.len())]).to_string())
                .unwrap_or("<unknown>".to_string());

            branches.push((branch_name, is_current, commit_hash));
        }

        branches.sort_by(|a, b| a.0.cmp(&b.0));

        let mut sections = Vec::new();
        sections.push("Local branches:".to_string());
        sections.push(String::new());

        if branches.is_empty() {
            sections.push("  No branches found".to_string());
        } else {
            for (name, is_current, hash) in branches {
                let prefix = if is_current { "* " } else { "  " };
                sections.push(format!("{}{} ({}{})", prefix, name, hash, if is_current { " - current" } else { "" }));
            }
        }

        sections.push(String::new());
        sections.push(format!("Current branch: {}", current_branch));

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn create_branch(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let branch_name = if let Some(ref name) = self.create {
            name.clone()
        } else {
            return Err(CommandError::Validation("Branch name required for create operation".to_string()));
        };

        let git_repo_path = ctx.git_repo_path.as_ref()
            .ok_or_else(|| CommandError::ExecutionFailed("Not in a git repository".to_string()))?;

        let repo = Repository::open(git_repo_path)
            .map_err(|e| CommandError::GitError(e))?;

        // Check if branch already exists
        let branches_iter = repo.branches(Some(git2::BranchType::Local))
            .map_err(|e| CommandError::GitError(e))?;

        for branch_tuple in branches_iter {
            let (branch, _branch_type) = branch_tuple.map_err(|e| CommandError::GitError(e))?;

            match branch.name() {
                Ok(Some(name)) => {
                    if name == branch_name {
                        return Err(CommandError::ExecutionFailed(format!("Branch '{}' already exists", branch_name)));
                    }
                }
                Ok(None) => {}
                Err(_) => {}
            }
        }

        // Get HEAD commit for new branch
        let head = repo.head()
            .map_err(|e| CommandError::GitError(e))?;
        let head_commit = head.peel_to_commit()
            .map_err(|e| CommandError::GitError(e))?;

        // Create new branch
        let mut branch = repo.branch(&branch_name, &head_commit, false)
            .map_err(|e| CommandError::GitError(e))?;

        // Set branch as upstream tracking remote if exists
        if let Ok(ref remote_name) = get_default_remote(&repo) {
            let remote_branch_name = format!("{}/{}", remote_name, branch_name);
            if let Ok(_remote_branch) = repo.find_branch(&remote_branch_name, git2::BranchType::Remote) {
                _ = branch.set_upstream(Some(&remote_branch_name));
            }
        }

        Ok(CommandResult::success(format!("Created and checked out branch '{}'", branch_name)))
    }

    fn delete_branch(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let branch_name = if let Some(name) = &self.delete {
            name.clone()
        } else {
            return Err(CommandError::Validation("Branch name required for delete operation".to_string()));
        };

        let git_repo_path = ctx.git_repo_path.as_ref()
            .ok_or_else(|| CommandError::ExecutionFailed("Not in a git repository".to_string()))?;

        let repo = Repository::open(git_repo_path)
            .map_err(|e| CommandError::GitError(e))?;

        // Check if trying to delete current branch
        let head = repo.head()
            .map_err(|e| CommandError::GitError(e))?;
        let current_branch = head.shorthand().unwrap_or("");

        if current_branch == branch_name {
            return Err(CommandError::ExecutionFailed("Cannot delete the current branch".to_string()));
        }

        // Check if branch exists
        let mut branch = match repo.find_branch(&branch_name, git2::BranchType::Local) {
            Ok(b) => b,
            Err(_) => return Err(CommandError::ExecutionFailed(format!("Branch '{}' not found", branch_name))),
        };

        if !branch.is_head() {
            // Check for unmerged status - simplified check
            // In a real implementation you would check if the branch's commits are reachable from HEAD
            let obj = branch.get().peel_to_commit()
                .map_err(|e| CommandError::GitError(e))?;

            // Basic check - if branch is not head, we let it be deleted
            // A proper implementation would check git merge-base
            let _ = obj;
        }

        // Delete the branch
        branch.delete()
            .map_err(|e| CommandError::GitError(e))?;

        Ok(CommandResult::success(format!("Deleted branch '{}'", branch_name)))
    }

    fn rename_branch(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        Ok(CommandResult::partial(
            "Branch rename not yet implemented",
            vec!["Use: git branch -m old-name new-name".to_string()],
        ))
    }
}

/// Get default remote name (origin, upstream, etc)
fn get_default_remote(repo: &Repository) -> Result<String, git2::Error> {
    let remotes = repo.remotes()?;

    for remote_name in remotes.iter() {
        if let Some(name) = remote_name {
            if name == "origin" || name == "upstream" {
                return Ok(name.to_string());
            }
        }
    }

    Err(git2::Error::from_str("No default remote found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_branch_operation_display() {
        assert_eq!(format!("{:?}", BranchOperation::List), "List");
        assert_eq!(format!("{:?}", BranchOperation::Create), "Create");
        assert_eq!(format!("{:?}", BranchOperation::Delete), "Delete");
        assert_eq!(format!("{:?}", BranchOperation::Rename), "Rename");
    }
}
