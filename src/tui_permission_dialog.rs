//! TUI Permission Dialog - Full interactive rendering

use crate::tui_input::TuiInputEvent;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

// Re-export for backward compatibility
pub use crate::tui_tools::{PermissionDialog, PermissionDialogResult};

/// Render permission dialog overlay
pub fn render_permission_dialog_overlay(
    f: &mut Frame,
    area: Rect,
    dialog: &PermissionDialog,
    elapsed_ms: u64,
    timeout_ms: u64,
) {
    // Clear the overlay area first
    f.render_widget(Clear, area);

    // Create centered dialog box
    let dialog_width = area.width.min(80);
    let dialog_height = area.height.min(15);

    let centered = centered_rect(dialog_width, dialog_height, area);

    // Split dialog into sections
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),  // Title
            Constraint::Length(5),  // Tool info
            Constraint::Length(2),  // Reason
            Constraint::Length(2),  // Instructions
            Constraint::Length(1),  // Progress
        ])
        .split(centered);

    // Title bar
    let title = Paragraph::new(Span::styled(
        "⚠ Permission Request",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(title, chunks[0]);

    // Tool information
    let tool_info = vec![
        Line::from(vec![
            Span::styled(
                "Tool: ",
                Style::default().fg(Color::Cyan),
            ),
            Span::styled(
                &dialog.tool_name,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "Input: ",
                Style::default().fg(Color::Cyan),
            ),
            Span::styled(
                format!("{:?}", dialog.input),
                Style::default(),
            ),
        ]),
    ];

    let tool_info_widget = Paragraph::new(tool_info)
        .block(Block::default().borders(Borders::ALL));

    f.render_widget(tool_info_widget, chunks[1]);

    // Reason
    let reason_widget = Paragraph::new(Span::styled(
        format!("Reason: {}", dialog.reason),
        Style::default().fg(Color::Yellow),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(reason_widget, chunks[2]);

    // Instructions
    let instructions = vec![
        " [Y] Approve",
        " [N] Deny",
        " [A] Always Allow",
    ];

    let instructions_text = instructions.join("   ");
    let instructions_widget = Paragraph::new(Span::styled(
        instructions_text,
        Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(instructions_widget, chunks[3]);

    // Progress bar (timeout countdown)
    let remaining_ratio = 1.0 - (elapsed_ms as f64 / timeout_ms as f64);
    let progress_blocks = ((centered.width as f64 * remaining_ratio).ceil() as usize)
        .min(centered.width as usize);
    let empty_blocks = centered.width as usize - progress_blocks;

    let progress_bar = "█".repeat(progress_blocks);
    let empty_bar = "░".repeat(empty_blocks);

    let progress_widget = Paragraph::new(Span::styled(
        format!("{}{} [{:.0}s]", progress_bar, empty_bar, remaining_ratio * 30.0),
        Style::default().fg(if remaining_ratio > 0.3 {
            Color::Green
        } else {
            Color::Red
        }),
    ));

    f.render_widget(progress_widget, chunks[4]);
}

/// Helper to create a centered rectangle
fn centered_rect(width: u16, height: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(r.height.saturating_sub(height) / 2),
            Constraint::Length(height),
            Constraint::Min(0),
        ])
        .split(r);

    popup_layout[1]
}

/// Handle TUI input for permission dialog
pub fn handle_permission_dialog_input(
    input: &TuiInputEvent,
    dialog: &mut PermissionDialog,
) -> PermissionDialogResult {
    // Only process key events when dialog has focus
    // (Check handled by caller)
    match input {
        TuiInputEvent::Key('y') | TuiInputEvent::Key('Y') => {
            PermissionDialogResult::Approved
        }
        TuiInputEvent::Key('n') | TuiInputEvent::Key('N') => {
            PermissionDialogResult::Denied
        }
        TuiInputEvent::Key('a') | TuiInputEvent::Key('A') => {
            PermissionDialogResult::AlwaysAllow
        }
        TuiInputEvent::Esc => {
            PermissionDialogResult::Denied // ESC = deny
        }
        _ => PermissionDialogResult::Pending,
    }
}

/// Permission dialog state for TUI
#[derive(Debug, Clone)]
pub struct TuiPermissionDialog {
    pub dialog: PermissionDialog,
    pub start_time: std::time::Instant,
    pub timeout_ms: u64,
    pub visible: bool,
    pub resolved: bool,
}

impl TuiPermissionDialog {
    pub fn new(tool_name: impl Into<String>, input: serde_json::Value, reason: impl Into<String>) -> Self {
        Self {
            dialog: PermissionDialog::new(tool_name, input, reason),
            start_time: std::time::Instant::now(),
            timeout_ms: 30000, // 30 seconds
            visible: true,
            resolved: false,
        }
    }

    pub fn with_timeout(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub fn handle_input(&mut self, input: &TuiInputEvent) -> PermissionDialogResult {
        let result = self.dialog.handle_key(match input {
            TuiInputEvent::Key(c) => *c,
            TuiInputEvent::Ctrl(c) => *c,
            TuiInputEvent::Esc => 'n', // Treat ESC as deny
            _ => return PermissionDialogResult::Pending,
        });

        if result.is_resolved() {
            self.resolved = true;
            self.visible = false;
        }

        result
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start_time.elapsed().as_millis() as u64
    }

    pub fn is_timed_out(&self) -> bool {
        self.elapsed_ms() > self.timeout_ms
    }

    pub fn progress_ratio(&self) -> f64 {
        1.0 - (self.elapsed_ms() as f64 / self.timeout_ms as f64)
    }
}

/// Permission dialog manager for TUI
pub struct TuiPermissionManager {
    active_dialog: Option<TuiPermissionDialog>,
    // Callback to send permission decision back
    // In real implementation, would use channels
}

impl TuiPermissionManager {
    pub fn new() -> Self {
        Self {
            active_dialog: None,
        }
    }

    /// Start a new permission dialog
    pub fn start_dialog(
        &mut self,
        tool_name: impl Into<String>,
        input: serde_json::Value,
        reason: impl Into<String>,
    ) {
        self.active_dialog = Some(TuiPermissionDialog::new(
            tool_name,
            input,
            reason,
        ));
    }

    /// Render the active dialog (if any)
    pub fn render(&self, f: &mut Frame) {
        if let Some(ref dialog) = self.active_dialog {
            if dialog.visible {
                render_permission_dialog_overlay(
                    f,
f.area(),
                    &dialog.dialog,
                    dialog.elapsed_ms(),
                    dialog.timeout_ms,
                );
            }
        }
    }

    /// Handle keyboard input
    pub fn handle_input(&mut self, input: &TuiInputEvent) -> Option<PermissionDialogResult> {
        if let Some(ref mut dialog) = self.active_dialog {
            if dialog.visible && !dialog.resolved {
                let result = dialog.handle_input(input);
                if result.is_resolved() {
                    self.active_dialog = None;
                    return Some(result);
                }
            }
        }
        None
    }

    /// Check if a dialog is currently active
    pub fn has_active_dialog(&self) -> bool {
        self.active_dialog
            .as_ref()
            .map(|d| d.visible && !d.resolved)
            .unwrap_or(false)
    }

    /// Check if the current dialog has timed out
    pub fn check_timeout(&mut self) -> Option<PermissionDialogResult> {
        if let Some(ref dialog) = self.active_dialog {
            if dialog.visible && !dialog.resolved && dialog.is_timed_out() {
                self.active_dialog = None;
                return Some(PermissionDialogResult::Denied); // Timeout = deny
            }
        }
        None
    }

    /// Get the active dialog (if any)
    pub fn active_dialog(&self) -> Option<&TuiPermissionDialog> {
        self.active_dialog.as_ref()
    }
}

impl Default for TuiPermissionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tui_permission_dialog_creation() {
        let dialog = TuiPermissionDialog::new(
            "bash",
            serde_json::json!({"command": "echo test"}),
            "Test permission",
        );

        assert!(dialog.visible);
        assert!(!dialog.resolved);
    }

    #[test]
    fn test_timeout_detection() {
        let dialog = TuiPermissionDialog::new("test", serde_json::Value::Null, "test")
            .with_timeout(10); // 10ms timeout

        tokio::time::sleep(tokio::time::Duration::from_millis(15)).await;

        assert!(dialog.is_timed_out());
    }

    #[test]
    fn test_input_handling() {
        let mut dialog = TuiPermissionDialog::new("test", serde_json::Value::Null, "test");

        let result = dialog.handle_input(&TuiInputEvent::Key('y'));
        assert_eq!(result, PermissionDialogResult::Approved);
        assert!(dialog.resolved);
    }
}
