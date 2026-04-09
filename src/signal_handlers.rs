//! Signal handlers for graceful shutdown and cleanup

use crate::worktree::WorktreeManager;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tracing::{info, warn};

/// Cleanup state that can be shared across signal handlers
#[derive(Clone)]
pub struct CleanupState {
    base_repo: PathBuf,
    worktree_cleanup_enabled: Arc<Mutex<bool>>,
    callback: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>,
}

impl CleanupState {
    pub fn new(base_repo: PathBuf) -> Self {
        Self {
            base_repo,
            worktree_cleanup_enabled: Arc::new(Mutex::new(false)),
            callback: Arc::new(Mutex::new(None)),
        }
    }

    pub fn enable_worktree_cleanup(&self) {
        let mut enabled = self.worktree_cleanup_enabled.lock().unwrap();
        *enabled = true;
    }

    pub fn is_worktree_cleanup_enabled(&self) -> bool {
        let enabled = self.worktree_cleanup_enabled.lock().unwrap();
        *enabled
    }

    pub fn set_callback(&self, callback: Box<dyn Fn() + Send + Sync>) {
        let mut cb = self.callback.lock().unwrap();
        *cb = Some(callback);
    }

    pub async fn perform_cleanup(&self) {
        info!("Performing cleanup...");

        // Execute callback if set
        if let Some(cb) = self.callback.lock().unwrap().as_ref() {
            cb();
        }

        // Cleanup worktrees if enabled
        if self.is_worktree_cleanup_enabled() {
            if let Err(e) = self.cleanup_worktrees().await {
                warn!("Worktree cleanup failed: {}", e);
            }
        }

        info!("Cleanup complete");
    }

    async fn cleanup_worktrees(&self) -> Result<()> {
        let manager = WorktreeManager::new(self.base_repo.clone());

        // Remove all worktrees created for agents
        let worktrees = manager.list_worktrees().await?;

        for worktree in worktrees {
            if worktree.path.display().to_string().contains(".git/worktrees") {
                let agent_id = worktree
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown");

                info!("Cleaning up worktree: {}", agent_id);

                if let Err(e) = manager.remove_worktree(agent_id).await {
                    warn!("Failed to remove worktree: {}", e);
                }
            }
        }

        // Prune any orphaned worktrees
        manager.prune_worktrees().await?;

        Ok(())
    }
}

/// Setup signal handlers
#[cfg(unix)]
pub fn setup_signal_handlers(state: CleanupState) -> Result<()> {
    use tokio::signal::unix::{signal, SignalKind};

    let state_clone = state.clone();

    // Handle SIGINT (Ctrl+C)
    let mut sigint = signal(SignalKind::interrupt())?;
    tokio::spawn(async move {
        loop {
            sigint.recv().await;
            info!("Received SIGINT, performing cleanup...");
            state_clone.perform_cleanup().await;
            std::process::exit(0);
        }
    });

    // Handle SIGTERM
    let stateterm = state.clone();
    let mut sigterm = signal(SignalKind::terminate())?;
    tokio::spawn(async move {
        loop {
            sigterm.recv().await;
            info!("Received SIGTERM, performing cleanup...");
            stateterm.perform_cleanup().await;
            std::process::exit(0);
        }
    });

    info!("Signal handlers registered (SIGINT, SIGTERM)");
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn setup_signal_handlers(state: CleanupState) -> Result<()> {
    // Windows doesn't have signal handlers in the same way
    // Ctrl+C is handled by the console, we can setup keyboard hooks if needed
    info!("Windows: Signal handlers not fully supported (Ctrl+C handled by console)");
    Ok(())
}

/// Register cleanup function to be called on shutdown
pub fn register_cleanup_function(state: CleanupState, f: Box<dyn Fn() + Send + Sync>) {
    state.set_callback(f);
    info!("Cleanup function registered");
}

/// Cleanup guard that runs on drop
pub struct CleanupGuard {
    state: Option<CleanupState>,
}

impl CleanupGuard {
    pub fn new(state: CleanupState) -> Self {
        Self {
            state: Some(state),
        }
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if let Some(state) = self.state.take() {
            // Run cleanup in a blocking fashion
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(state.perform_cleanup());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cleanup_state_creation() {
        let state = CleanupState::new(PathBuf::from("/test/repo"));
        assert!(!state.is_worktree_cleanup_enabled());
        
        state.enable_worktree_cleanup();
        assert!(state.is_worktree_cleanup_enabled());
    }

    #[test]
    fn test_cleanup_guard() {
        let state = CleanupState::new(PathBuf::from("/test/repo"));
        let state_clone = state.clone();
        
        state_clone.set_callback(Box::new(|| {
            println!("Cleanup callback executed");
        }));

        {
            let _guard = CleanupGuard::new(state);
            // Guard will cleanup when it goes out of scope
        }
        // Callback should have been called
    }
}
