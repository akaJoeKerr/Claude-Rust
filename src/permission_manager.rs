//! Interactive permission dialog handler

use crate::tui_tools::{PermissionDialog, PermissionDialogResult};
use crate::tool_executor::ToolCallResult;
use crate::permissions::PermissionChecker;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode};
use std::sync::mpsc::{self, Sender, Receiver};
use std::thread;
use std::time::Duration;

/// Permission approval decision from user
#[derive(Debug, Clone, PartialEq)]
pub enum UserPermissionDecision {
    Approve,
    ApproveAlways,
    Deny,
    Timeout,
}

/// Permission request that needs user approval
#[derive(Debug, Clone)]
pub struct PermissionRequest {
    pub tool_name: String,
    pub input: serde_json::Value,
    pub reason: String,
    pub tool_use_id: String,
}

impl PermissionRequest {
    pub fn from_result(result: &ToolCallResult) -> Self {
        Self {
            tool_name: result.tool_name.clone(),
            input: result.input.clone(),
            reason: format!("Permission required for: {}", result.tool_name),
            tool_use_id: result.tool_use_id.clone(),
        }
    }
}

/// Interactive permission manager
pub struct PermissionManager {
    decision_sender: Sender<PermissionDialogEvent>,
    decision_receiver: Receiver<UserPermissionDecision>,
    current_dialog: Option<PermissionDialog>,
}

/// Events for permission dialog state machine
#[derive(Debug, Clone)]
pub enum PermissionDialogEvent {
    ShowDialog {
        tool_name: String,
        input: serde_json::Value,
        reason: String,
    },
    KeyInput(char),
    Close,
}

impl PermissionManager {
    pub fn new() -> Self {
        let (decision_sender, _decision_receiver) = mpsc::channel::<PermissionDialogEvent>();
        let (_decision_sender2, decision_receiver) = mpsc::channel::<UserPermissionDecision>();

        Self {
            decision_sender,
            decision_receiver,
            current_dialog: None,
        }
    }

    /// Request user permission for a tool call
    pub async fn request_permission(
        &mut self,
        tool_name: impl Into<String>,
        input: serde_json::Value,
        reason: impl Into<String>,
        timeout_ms: u64,
    ) -> UserPermissionDecision {
        let tool_name = tool_name.into();
        let reason = reason.into();

        // Create dialog object for TUI rendering
        let dialog = PermissionDialog::new(
            tool_name.clone(),
            input.clone(),
            reason.clone(),
        );
        self.current_dialog = Some(dialog);

        // Send show dialog event
        self.decision_sender
            .send(PermissionDialogEvent::ShowDialog {
                tool_name,
                input,
                reason,
            })
            .expect("Failed to send show dialog event");

        // Wait for user decision with timeout
        match self
            .decision_receiver
            .recv_timeout(Duration::from_millis(timeout_ms))
        {
            Ok(decision) => {
                self.current_dialog = None;
                decision
            }
            Err(_) => {
                self.current_dialog = None;
                UserPermissionDecision::Timeout
            }
        }
    }

    /// Handle a key press from TUI (forwarded to permission dialog)
    pub fn handle_key(&mut self, key: char) {
        if let Some(ref mut dialog) = self.current_dialog {
            let result = dialog.handle_key(key);
            if result.is_resolved() {
                let decision = match result {
                    PermissionDialogResult::Approved => UserPermissionDecision::Approve,
                    PermissionDialogResult::Denied => UserPermissionDecision::Deny,
                    PermissionDialogResult::AlwaysAllow => UserPermissionDecision::ApproveAlways,
                    PermissionDialogResult::Pending => return,
                };

                self.decision_sender
                    .send(PermissionDialogEvent::Close)
                    .expect("Failed to send close event");

                self.current_dialog = None;
            }
        }
    }

    /// Get current dialog for rendering (if active)
    pub fn current_dialog(&self) -> Option<&PermissionDialog> {
        self.current_dialog.as_ref()
    }

    /// Check if a permission dialog is currently active
    pub fn has_active_dialog(&self) -> bool {
        self.current_dialog.is_some()
    }
}

impl Default for PermissionManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Batch permission requester for multiple tool calls
pub struct BatchPermissionRequester {
    requests: Vec<PermissionRequest>,
    decisions: Vec<(String, UserPermissionDecision)>,
}

impl BatchPermissionRequester {
    pub fn new() -> Self {
        Self {
            requests: Vec::new(),
            decisions: Vec::new(),
        }
    }

    /// Add a permission request
    pub fn add_request(&mut self, request: PermissionRequest) {
        self.requests.push(request);
    }

    /// Request all permissions at once (in future: show multiple in TUI)
    pub async fn request_all(
        &mut self,
        manager: &mut PermissionManager,
    ) -> Result<Vec<(String, UserPermissionDecision)>> {
        for request in &self.requests {
            let decision = manager
                .request_permission(
                    &request.tool_name,
                    request.input.clone(),
                    &request.reason,
                    30000, // 30 second timeout
                )
                .await;

            self.decisions
                .push((request.tool_use_id.clone(), decision));
        }

        Ok(self.decisions.clone())
    }

    /// Check if any requests are pending
    pub fn has_pending(&self) -> bool {
        self.requests.len() > self.decisions.len()
    }

    /// Get all resolved decisions
    pub fn get_decisions(&self) -> &[(String, UserPermissionDecision)] {
        &self.decisions
    }
}

impl Default for BatchPermissionRequester {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_manager_creation() {
        let manager = PermissionManager::new();
        assert!(!manager.has_active_dialog());
    }

    #[test]
    fn test_batch_requester() {
        let mut requester = BatchPermissionRequester::new();
        assert!(!requester.has_pending());

        requester.add_request(PermissionRequest {
            tool_name: "bash".to_string(),
            input: serde_json::json!({"command": "echo test"}),
            reason: "Test".to_string(),
            tool_use_id: "test-id".to_string(),
        });

        assert!(requester.has_pending());
    }
}
