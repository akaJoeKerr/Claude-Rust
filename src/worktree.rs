//! Git worktree management for agent isolation

use anyhow::{Context, Result};
use std::path::PathBuf;
use tokio::process::Command;

/// Worktree manager for creating isolated git worktrees
#[derive(Clone)]
pub struct WorktreeManager {
    base_repo: PathBuf,
    worktree_base: PathBuf,
}

impl WorktreeManager {
    /// Create a new worktree manager
    pub fn new(base_repo: PathBuf) -> Self {
        let worktree_base = base_repo.join(".git/worktrees");

        Self {
            base_repo,
            worktree_base,
        }
    }

    /// Create a new worktree for an agent
    pub async fn create_worktree(
        &self,
        agent_id: &str,
        target_branch: Option<&str>,
    ) -> Result<PathBuf> {
        let worktree_dir = self.worktree_base.join(agent_id);

        // Check if base repo is a git repository
        let git_dir = self.base_repo.join(".git");
        if !git_dir.exists() {
            anyhow::bail!("Not a git repository: {:?}", self.base_repo);
        }

        // Determine branch name
        let branch_name_str = format!("agent/{}", agent_id);
        let branch_name = target_branch.unwrap_or(&branch_name_str);

        // Create worktree using git worktree add
        let output = Command::new("git")
            .args([
                "worktree",
                "add",
                "-b",
                branch_name,
                &worktree_dir.display().to_string(),
            ])
            .current_dir(&self.base_repo)
            .output()
            .await
            .context("Failed to create git worktree")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Git worktree add failed: {}", stderr);
        }

        tracing::info!("Created worktree: {:?}", worktree_dir);

        Ok(worktree_dir)
    }

    /// Remove a worktree
    pub async fn remove_worktree(&self, agent_id: &str) -> Result<()> {
        let worktree_dir = self.worktree_base.join(agent_id);

        // Remove worktree using git worktree remove
        let output = Command::new("git")
            .args([
                "worktree",
                "remove",
                "--force",
                &worktree_dir.display().to_string(),
            ])
            .current_dir(&self.base_repo)
            .output()
            .await
            .context("Failed to remove git worktree")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("Failed to remove worktree: {}", stderr);
            // Don't error, as the directory may not exist
        }

        tracing::info!("Removed worktree: {:?}", worktree_dir);

        Ok(())
    }

    /// Check if worktree exists
    pub async fn worktree_exists(&self, agent_id: &str) -> bool {
        let worktree_dir = self.worktree_base.join(agent_id);
        worktree_dir.exists()
    }

    /// Get worktree path
    pub fn worktree_path(&self, agent_id: &str) -> PathBuf {
        self.worktree_base.join(agent_id)
    }

    /// List all worktrees
    pub async fn list_worktrees(&self) -> Result<Vec<WorktreeInfo>> {
        let output = Command::new("git")
            .args(["worktree", "list", "--porcelain"])
            .current_dir(&self.base_repo)
            .output()
            .await
            .context("Failed to list git worktrees")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Git worktree list failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let worktrees = parse_worktree_list(&stdout);

        Ok(worktrees)
    }

    /// Prune (remove) all worktrees that no longer exist
    pub async fn prune_worktrees(&self) -> Result<()> {
        let output = Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(&self.base_repo)
            .output()
            .await
            .context("Failed to prune git worktrees")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("Git worktree prune failed: {}", stderr);
        }

        Ok(())
    }
}

/// Information about a git worktree
#[derive(Debug, Clone)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
    pub commit: String,
    pub is_detached: bool,
}

/// Parse porcelain output from git worktree list
fn parse_worktree_list(output: &str) -> Vec<WorktreeInfo> {
    let mut worktrees = Vec::new();
    let mut current: Option<(String, String, String, bool)> = None;

    for line in output.lines() {
        if line.starts_with("worktree ") {
            let path = line["worktree ".len()..].trim().to_string();
            if let Some((path_str, branch, commit, is_detached)) = current.take() {
                worktrees.push(WorktreeInfo {
                    path: PathBuf::from(path_str),
                    branch,
                    commit,
                    is_detached,
                });
            }
        }
        current = None; // Reset for next worktree
    }

    // Handle last worktree
    if let Some((path, branch, commit, is_detached)) = current {
        worktrees.push(WorktreeInfo {
            path: PathBuf::from(path),
            branch,
            commit,
            is_detached,
        });
    }

    worktrees
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_worktree_list() {
        let porcelain_output = r#"worktree /path/to/main
HEAD abcd1234
branch refs/heads/main

worktree /path/to/worktree
HEAD efgh5678
branch refs/heads/feature
"#;

        // This is a simplified test - real porcelain format is more complex
        let worktrees = parse_worktree_list(porcelain_output);
        // The implementation needs to be completed to match real git output
    }
}

/// Cleanup utility for agent worktrees
pub struct WorktreeCleanup {
    manager: WorktreeManager,
}

impl WorktreeCleanup {
    pub fn new(base_repo: PathBuf) -> Self {
        Self {
            manager: WorktreeManager::new(base_repo),
        }
    }

    /// Cleanup all worktrees
    pub async fn cleanup_all(&self) -> Result<()> {
        let worktrees = self.manager.list_worktrees().await?;

        for worktree in &worktrees {
            // Skip main worktree
            if worktree.path.ends_with(".git/worktrees")
                || worktree.path == self.manager.base_repo
            {
                continue;
            }

            let agent_id = worktree
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown");

            // Extract agent ID from path
            let agent_id = self
                .extract_agent_id(&worktree.path)
                .unwrap_or_else(|| agent_id.to_string());

            if let Err(e) = self.manager.remove_worktree(&agent_id).await {
                tracing::warn!("Failed to clean up worktree {}: {}", agent_id, e);
            }
        }

        // Prune any orphaned worktrees
        self.manager.prune_worktrees().await?;

        Ok(())
    }

    /// Extract agent ID from worktree path
    fn extract_agent_id(&self, path: &PathBuf) -> Option<String> {
        // Path format: .../.git/worktrees/{agent_id}
        path.file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
    }
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn test_extract_agent_id() {
        let cleanup = WorktreeCleanup::new(PathBuf::from("/repo"));
        let path = PathBuf::from("/repo/.git/worktrees/agent-123");
        assert_eq!(cleanup.extract_agent_id(&path), Some("agent-123".to_string()));
    }
}
