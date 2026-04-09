//! Enhanced TUI components for tool display and permissions

use crate::tool_executor::ToolCallResult;
use crate::types::permission::PermissionDecision;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

/// Render tool execution results in TUI
pub fn render_tool_results(f: &mut Frame, area: Rect, results: &[ToolCallResult]) {
    if results.is_empty() {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(results.len() as u16 + 2), // Tool results
            Constraint::Min(0), // Remaining space
        ])
        .split(area);

    let tool_lines: Vec<Line> = results
        .iter()
        .map(|result| {
            let icon = match result.permission_decision {
                PermissionDecision::Allow => {
                    if result.is_success() {
                        Span::styled("✓", Style::default().fg(Color::Green))
                    } else {
                        Span::styled("✗", Style::default().fg(Color::Red))
                    }
                }
                PermissionDecision::Ask { .. } => {
                    Span::styled("?", Style::default().fg(Color::Yellow))
                }
                PermissionDecision::Deny { .. } => {
                    Span::styled("⛔", Style::default().fg(Color::Red))
                }
            };

            let name = Span::styled(
                format!(" {}", result.tool_name),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            );

            let duration = Span::styled(
                format!(" {}ms", result.duration_ms),
                Style::default().fg(Color::DarkGray),
            );

            Line::from(vec![icon, name, duration])
        })
        .collect();

    let tool_text = Text::from(tool_lines);

    let tool_widget = Paragraph::new(tool_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!("Tool Executions ({})", results.len())),
        )
        .wrap(Wrap { trim: false });

    f.render_widget(tool_widget, chunks[0]);
}

/// Render detailed tool result (expandable)
pub fn render_tool_detail(
    f: &mut Frame,
    area: Rect,
    result: &ToolCallResult,
    selected: bool,
) {
    let style = if selected {
        Style::default().bg(Color::DarkGray)
    } else {
        Style::default()
    };

    let input_text = format!("Input:\n{}", result.input);
    let output_text = format!("Output:\n{}", result.output_content());
    let decision_text = format!("Permission: {:?}", result.permission_decision);

    let content = vec![
        Line::from(Span::styled(input_text, style)),
        Line::from(""),
        Line::from(Span::styled(output_text, style)),
        Line::from(""),
        Line::from(Span::styled(decision_text, style)),
    ];

    let tool_detail = Paragraph::new(content)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!("{} Details", result.tool_name)),
        )
        .wrap(Wrap { trim: false });

    f.render_widget(tool_detail, area);
}

/// Render permission request dialog
pub fn render_permission_dialog(
    f: &mut Frame,
    area: Rect,
    tool_name: &str,
    input: &serde_json::Value,
    reason: &str,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),  // Title
            Constraint::Length(5),  // Tool info
            Constraint::Length(3),  // Reason
            Constraint::Length(2),  // Instructions
        ])
        .split(area);

    // Title
    let title = Paragraph::new(Span::styled(
        "Permission Request",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(title, chunks[0]);

    // Tool info
    let tool_info = vec![
        Line::from(vec![
            Span::styled("Tool: ", Style::default().fg(Color::Cyan)),
            Span::styled(tool_name, Style::default().add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Input: ", Style::default().fg(Color::Cyan)),
            Span::styled(
                serde_json::to_string(input).unwrap_or_else(|_| String::from("N/A")),
                Style::default()
            ),
        ]),
    ];

    let tool_info_widget = Paragraph::new(tool_info)
        .block(Block::default().borders(Borders::ALL));

    f.render_widget(tool_info_widget, chunks[1]);

    // Reason
    let reason_text = format!("Reason: {}", reason);
    let reason_widget = Paragraph::new(Span::styled(
        reason_text,
        Style::default().fg(Color::Yellow),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(reason_widget, chunks[2]);

    // Instructions
    let instructions = Paragraph::new(Span::styled(
        "Press 'y' to approve, 'n' to deny, 'a' to always allow",
        Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD),
    ))
    .block(Block::default().borders(Borders::ALL));

    f.render_widget(instructions, chunks[3]);
}

/// Permission dialog state
#[derive(Debug, Clone)]
pub struct PermissionDialog {
    pub tool_name: String,
    pub input: serde_json::Value,
    pub reason: String,
    pub visible: bool,
}

impl PermissionDialog {
    pub fn new(tool_name: impl Into<String>, input: serde_json::Value, reason: impl Into<String>) -> Self {
        Self {
            tool_name: tool_name.into(),
            input,
            reason: reason.into(),
            visible: true,
        }
    }

    pub fn handle_key(&mut self, key: char) -> PermissionDialogResult {
        match key {
            'y' | 'Y' => PermissionDialogResult::Approved,
            'n' | 'N' => PermissionDialogResult::Denied,
            'a' | 'A' => PermissionDialogResult::AlwaysAllow,
            _ => PermissionDialogResult::Pending,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PermissionDialogResult {
    Pending,
    Approved,
    Denied,
    AlwaysAllow,
}

impl PermissionDialogResult {
    pub fn is_resolved(&self) -> bool {
        !matches!(self, PermissionDialogResult::Pending)
    }

    pub fn is_approved(&self) -> bool {
        matches!(self, PermissionDialogResult::Approved | PermissionDialogResult::AlwaysAllow)
    }
}
