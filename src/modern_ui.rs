//! Modern Claude Code style UI with agent capabilities
//!
//! Features: Continuous chat, Tool execution, Workflow visualization

use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier as RatuIModifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Terminal,
};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, Stdout};
use std::sync::Arc;
use std::cmp::min;
use tokio::sync::mpsc;
use syntect::{
    parsing::SyntaxSet,
    highlighting::{Theme, ThemeSet},
};
use regex::Regex;
use lazy_static::lazy_static;

use crate::api::AnthropicClient;
use crate::permissions::PermissionChecker;
use crate::repl::Repl;
use crate::tools::ToolRegistry;
use crate::types::{message::*, ToolContext};

lazy_static! {
    static ref SYNTAX_SET: SyntaxSet = SyntaxSet::load_defaults_newlines();
    static ref THEME: Theme = ThemeSet::load_defaults().themes["base16-ocean.dark"].clone();
    static ref CODE_BLOCK_REGEX: Regex = Regex::new(r"```(\w*)\n([^`]+)```").unwrap();
}

const JOKER_PURPLE: Color = Color::Rgb(128, 0, 128);
const JOKER_DARK: Color = Color::Rgb(20, 20, 30);
const JOKER_LIGHT: Color = Color::Rgb(40, 40, 60);

/// Chat message with formatting
#[derive(Debug, Clone)]
struct ChatMessage {
    timestamp: String,
    role: String,
    content: String,
}

/// Tool execution state with detailed information
#[derive(Debug, Clone)]
pub struct ToolExecution {
    name: String,
    status: String,
    output_summary: String,
    duration_ms: u64,
    timestamp: String,
}

/// Agent status and current mode
#[derive(Debug, Clone)]
pub struct AgentStatus {
    /// Current agent type
    agent_type: String,
    /// Current mode (idle, planning, executing, thinking)
    mode: AgentMode,
    /// Task progress (0-100)
    task_progress: Option<u8>,
    /// Network status
    network_status: NetworkStatus,
    /// Active task description
    active_task: Option<String>,
    /// Tool execution count in current session
    tool_count: usize,
}

#[derive(Debug, Clone)]
pub enum AgentMode {
    Idle,
    Planning,
    Executing,
    Thinking,
}

#[derive(Debug, Clone)]
pub enum NetworkStatus {
    Connected,
    Connecting,
    Disconnected,
    Error,
}

impl std::fmt::Display for AgentMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentMode::Idle => write!(f, "idle"),
            AgentMode::Planning => write!(f, "planning"),
            AgentMode::Executing => write!(f, "executing"),
            AgentMode::Thinking => write!(f, "thinking"),
        }
    }
}

impl std::fmt::Display for NetworkStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetworkStatus::Connected => write!(f, "connected"),
            NetworkStatus::Connecting => write!(f, "connecting"),
            NetworkStatus::Disconnected => write!(f, "offline"),
            NetworkStatus::Error => write!(f, "error"),
        }
    }
}

impl AgentStatus {
    pub fn new() -> Self {
        Self {
            agent_type: "Main".to_string(),
            mode: AgentMode::Idle,
            task_progress: None,
            network_status: NetworkStatus::Connected,
            active_task: None,
            tool_count: 0,
        }
    }

    pub fn set_mode(&mut self, mode: AgentMode) {
        self.mode = mode;
    }

    pub fn set_progress(&mut self, progress: u8) {
        self.task_progress = Some(progress.min(100));
    }

    pub fn set_network(&mut self, status: NetworkStatus) {
        self.network_status = status;
    }

    pub fn set_agent_type(&mut self, agent_type: &str) {
        self.agent_type = agent_type.to_string();
    }

    pub fn set_active_task(&mut self, task: Option<&str>) {
        self.active_task = task.map(|s| s.to_string());
    }

    pub fn increment_tool_count(&mut self) {
        self.tool_count += 1;
    }

    pub fn icon(&self) -> &'static str {
        match self.mode {
            AgentMode::Idle => "💤",
            AgentMode::Planning => "📋",
            AgentMode::Executing => "⚡",
            AgentMode::Thinking => "🤔",
        }
    }

    pub fn network_icon(&self) -> &'static str {
        match self.network_status {
            NetworkStatus::Connected => "🌐",
            NetworkStatus::Connecting => "🔄",
            NetworkStatus::Disconnected => "📴",
            NetworkStatus::Error => "⚠️",
        }
    }

    pub fn progress_bar(&self) -> String {
        if let Some(progress) = self.task_progress {
            let filled = (progress as f32 / 100.0 * 20.0) as usize;
            let bar = "█".repeat(filled);
            let empty = "░".repeat(20 - filled);
            format!("[{}{}] {}%", bar, empty, progress)
        } else {
            "[                    ]".to_string()
        }
    }
}

/// Modern Claude Code style UI
pub struct ClaudeCodeUI {
    messages: Vec<ChatMessage>,
    input_buffer: String,
    tool_executions: Vec<ToolExecution>,
    agent_status: AgentStatus,
}

impl ClaudeCodeUI {
    pub fn new() -> Self {
        Self {
            messages: Vec::new(),
            input_buffer: String::new(),
            tool_executions: Vec::new(),
            agent_status: AgentStatus::new(),
        }
    }

    /// Get language name for syntax highlighting
    fn get_language_for_code(lang: &str) -> &'static str {
        match lang.to_lowercase().as_str() {
            "rs" | "rust" => "Rust",
            "py" | "python" => "Python",
            "js" | "javascript" => "JavaScript",
            "ts" | "typescript" => "TypeScript",
            "tsx" => "TypeScript React",
            "jsx" => "JavaScript React",
            "go" => "Go",
            "java" => "Java",
            "c" => "C",
            "cpp" | "c++" => "C++",
            "cs" | "csharp" => "C#",
            "sh" | "bash" => "Bash",
            "zsh" => "Bash",
            "powershell" | "ps1" => "PowerShell",
            "html" => "HTML",
            "css" => "CSS",
            "scss" | "sass" => "SCSS",
            "json" => "JSON",
            "yaml" | "yml" => "YAML",
            "toml" => "TOML",
            "xml" => "XML",
            "sql" => "SQL",
            "md" | "markdown" => "Markdown",
            "rb" | "ruby" => "Ruby",
            "php" => "PHP",
            "swift" => "Swift",
            "kt" | "kotlin" => "Kotlin",
            "dart" => "Dart",
            "lua" => "Lua",
            "r" => "R",
            "scala" => "Scala",
            "haskell" => "Haskell",
            "erlang" => "Erlang",
            "elixir" | "ex" | "exs" => "Elixir",
            _ => "Plain Text",
        }
    }

    /// Format message with code highlighting
    fn format_message_with_code(content: &str) -> Vec<String> {
        let mut lines = Vec::new();
        let mut remaining = content;
        let mut last_end = 0;

        for cap in CODE_BLOCK_REGEX.captures_iter(content) {
            let lang = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let code = cap.get(2).map(|m| m.as_str()).unwrap_or("");

            // Add any text before the code block
            let before = &content[last_end..cap.get(0).unwrap().start()];
            if !before.is_empty() {
                for line in before.lines() {
                    lines.push(line.to_string());
                }
            }

            // Add code block with language tag
            let language_name = Self::get_language_for_code(lang);
            lines.push(format!("┌─ {} {} ", "─".repeat(40), language_name));
            for line in code.lines().take(15) { // Limit code display
                lines.push(format!("│ {}", line));
            }
            if code.lines().count() > 15 {
                lines.push("│ ... (truncated)".to_string());
            }
            lines.push("└".repeat(45));

            last_end = cap.get(0).unwrap().end();
            remaining = &content[last_end..];
        }

        // Add any remaining text after last code block
        if !remaining.is_empty() {
            for line in remaining.lines() {
                lines.push(line.to_string());
            }
        }

        if lines.is_empty() {
            lines.push(content.to_string());
        }

        lines
    }

    pub fn add_message(&mut self, role: &str, content: &str) {
        let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.messages.push(ChatMessage {
            timestamp,
            role: role.to_string(),
            content: content.to_string(),
        });
    }

    pub fn clear_messages(&mut self) {
        self.messages.clear();
    }

    /// Run the TUI with proper error handling
    pub async fn run(
        &mut self,
        repl: &mut Repl,
    ) -> anyhow::Result<()> {
        let (tx, mut rx) = mpsc::channel(100);

        // Input handling in background
        let input_tx = tx.clone();
        tokio::spawn(async move {
            loop {
                if event::poll(std::time::Duration::from_millis(50)).unwrap_or(false) {
                    match event::read() {
                        Ok(Event::Key(key)) => {
                            if key.kind == KeyEventKind::Press {
                                let _ = input_tx.send(key).await;
                            }
                        }
                        _ => {}
                    }
                }
            }
        });

        // Initialize terminal with proper error handling
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;

        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        let mut messages_history: Vec<Message> = Vec::new();
        let mut running = true;

        while running {
            // Draw UI
            if let Err(e) = self.draw(&mut terminal) {
                eprintln!("UI draw error: {e}");
                // Continue running but log the error
            }

            // Process events
            if let Some(key) = rx.recv().await {
                match key.code {
                    KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        running = false;
                    }
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        running = false;
                    }
                    KeyCode::Enter => {
                        let input = self.input_buffer.trim().to_string();
                        self.input_buffer.clear();

                        if !input.is_empty() {
                            if input == "quit" || input == "exit" {
                                running = false;
                            } else {
                                self.add_message("user", &input);
                                if let Err(e) = self.process_input(&mut messages_history, repl, &input).await {
                                    self.add_message("error", &format!("Error: {}", e));
                                }
                            }
                        }
                    }
                    KeyCode::Char(c) => {
                        self.input_buffer.push(c);
                    }
                    KeyCode::Backspace => {
                        self.input_buffer.pop();
                    }
                    KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        // Clear screen
                        messages_history.clear();
                        self.clear_messages();
                        self.tool_executions.clear();
                        self.add_message("system", "Screen cleared");
                    }
                    _ => {}
                }
            }
        }

        // Cleanup terminal
        disable_raw_mode()?;
        execute!(io::stdout(), LeaveAlternateScreen)?;

        Ok(())
    }

    /// Process user input with tool execution handling
    async fn process_input(
        &mut self,
        messages_history: &mut Vec<Message>,
        repl: &mut Repl,
        input: &str,
    ) -> anyhow::Result<()> {
        self.add_message("system", "🔄 Processing...");

        messages_history.push(Message::user(input));

        // Process with REPL
        match repl.process_message(messages_history.clone()).await {
            Ok(result) => {
                // Update message history
                *messages_history = result.messages.clone();

                // Clear previous tool executions
                self.tool_executions.clear();

                // Add tool execution results
                for tool_result in &result.tool_results {
                    let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
                    let output_summary = self.format_tool_output(&tool_result.output_content());
                    self.tool_executions.push(ToolExecution {
                        name: tool_result.tool_name.clone(),
                        status: if tool_result.is_success() {
                            "✓ Success".to_string()
                        } else {
                            "✗ Failed".to_string()
                        },
                        output_summary,
                        duration_ms: (tool_result.duration_ms as u64).min(u64::MAX),
                        timestamp,
                    });
                }

                // Update agent status
                if !result.tool_results.is_empty() {
                    self.agent_status.set_mode(AgentMode::Executing);
                    self.agent_status.set_active_task(Some(&format!("Executing {} tools", result.tool_results.len())));
                    if result.iterations_used > 1 {
                        self.agent_status.set_progress(50);
                    }
                }

                // Remove processing message
                self.remove_last_system_message();

                // Show assistant response or tool summary
                if let Some(text) = &result.assistant_response {
                    self.add_message("assistant", text);
                }

                // Add tool summary if any tools were executed
                if !self.tool_executions.is_empty() {
                    let summary = self.tool_summary();
                    self.add_message("system", &summary);
                }
            }
            Err(e) => {
                self.remove_last_system_message();
                self.add_message("error", &format!("❌ Error: {}", e));
            }
        }

        Ok(())
    }

    /// Format tool output for display
    fn format_tool_output(&self, output: &str) -> String {
        let mut result = output.to_string();

        // Truncate long outputs
        if result.len() > 500 {
            result = format!("{}... (truncated)", &result[..500]);
        }

        // Replace newlines with spaces for single-line display
        result.replace('\n', " ")
    }

    /// Generate tool execution summary
    fn tool_summary(&self) -> String {
        if self.tool_executions.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = self.tool_executions
                .iter()
                .map(|t| format!("{} ({})", t.name, t.status))
                .collect();
            format!("🔧 Tools: {}", parts.join(", "))
        }
    }

    fn remove_last_system_message(&mut self) {
        if let Some(last) = self.messages.last() {
            if last.role == "system" {
                self.messages.pop();
            }
        }
    }

    /// Draw the UI with improved layout
    fn draw(&self, terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> anyhow::Result<()> {
        let message_count = format!("({} messages)", self.messages.len());
        let tool_count = format!("({} tools)", self.tool_executions.len());

        terminal.draw(|f| {
            let size = f.size();

            // Header
            let header = Paragraph::new(Line::from(vec![
                Span::styled("🤖 Joker", Style::default().fg(Color::Cyan).add_modifier(ratatui::style::Modifier::BOLD)),
                Span::raw(" | "),
                Span::styled(&message_count, Style::default().fg(Color::DarkGray)),
                Span::raw(" | "),
                Span::styled(&tool_count, Style::default().fg(Color::DarkGray)),
            ]))
                .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(JOKER_PURPLE)))
                .alignment(Alignment::Left);

            let (progress_bar, progress_percent) = if let Some(progress) = self.agent_status.task_progress {
                let filled = (progress as f32 / 100.0 * 30.0) as usize;
                let bar = "█".repeat(filled);
                let empty = "░".repeat(30 - filled);
                (format!("{}{} {}", bar, empty, progress), progress.to_string())
            } else {
                ("".to_string(), "100".to_string())
            };

            // Agent status panel
            let agent_type_label = format!("Agent: {}", self.agent_status.agent_type);
            let agent_mode_label = format!("[{}]", self.agent_status.mode);
            let task_label = self.agent_status.active_task.clone().unwrap_or("Idle".to_string());
            let network_label = format!("Network: {}", self.agent_status.network_status);
            let progress_label = if !progress_bar.is_empty() { progress_bar.clone() } else { "No active task".to_string() };

            let status_lines = vec![
                Line::from(vec![
                    Span::styled(self.agent_status.icon(), Style::default().fg(Color::Cyan)),
                    Span::raw(" "),
                    Span::styled(&agent_type_label, Style::default().fg(Color::White)),
                    Span::raw(" "),
                    Span::styled(&agent_mode_label, Style::default().fg(Color::Yellow)),
                ]),
                Line::from(vec![
                    Span::styled("Task: ", Style::default().fg(Color::Cyan)),
                    Span::styled(&task_label, Style::default().fg(Color::White)),
                ]),
                Line::from(vec![
                    Span::styled("Progress: ", Style::default().fg(Color::Cyan)),
                    Span::styled(&progress_label, Style::default().fg(Color::Green)),
                ]),
                Line::from(vec![
                    Span::styled(self.agent_status.network_icon(), Style::default().fg(Color::White)),
                    Span::raw(" "),
                    Span::styled(&network_label, Style::default().fg(JOKER_PURPLE)),
                ]),
            ];

            // Split screen: header, chat + status (side by side), tools, input
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .margin(1)
                .constraints([
                    Constraint::Length(3),  // Header
                    Constraint::Min(10),   // Main area (split into chat and status)
                    Constraint::Length(min(5, self.tool_executions.len() as u16 + 2)), // Tools
                    Constraint::Length(3),  // Input
                ])
                .split(size);

            // Split main area into chat and status
            let main_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Min(40),  // Chat area
                    Constraint::Length(25), // Status panel
                ])
                .split(chunks[1]);

            f.render_widget(header, chunks[0]);

            // Status panel
            let status_panel = Paragraph::new(status_lines)
                .block(Block::default()
                    .borders(Borders::ALL)
                    .title("Agent Status")
                    .border_style(Style::default().fg(JOKER_PURPLE)))
                .alignment(Alignment::Left);

            f.render_widget(status_panel, main_chunks[1]);

            // Chat messages
            let chat_items: Vec<ListItem> = self.messages
                .iter()
                .rev() // Show newest first
                .take(50) // Limit to prevent rendering issues
                .collect::<Vec<_>>()
                .into_iter()
                .rev() // Reverse back to correct order
                .map(|msg| {
                    let (icon, color) = match msg.role.as_str() {
                        "user" => ("👤 ", Color::Cyan),
                        "assistant" => ("🤖 ", Color::Green),
                        "system" => ("⚙️ ", Color::Yellow),
                        "error" => ("❌ ", Color::Red),
                        _ => ("📝 ", Color::White),
                    };

                    let timestamp_str = format!("[{}] ", msg.timestamp);
                    let formatted_content = Self::format_message_with_code(&msg.content);

                    let lines: Vec<Line> = formatted_content
                        .into_iter()
                        .map(move |line| {
                            Line::from(vec![
                                Span::styled(icon.to_string(), Style::default().fg(color)),
                                Span::raw(timestamp_str.clone()),
                                Span::styled(line, Style::default().fg(Color::White)),
                            ])
                        })
                        .collect();

                    ListItem::new(lines)
                })
                .collect();

            let chat_list = List::new(chat_items)
                .block(Block::default().borders(Borders::ALL).title("Messages").border_style(Style::default().fg(Color::DarkGray)));

            f.render_widget(chat_list, main_chunks[0]);

            // Tool executions panel
            if !self.tool_executions.is_empty() {
                let tool_items: Vec<ListItem> = self.tool_executions
                    .iter()
                    .map(|tool| {
                        let color = if tool.status.contains("Success") {
                            Color::Green
                        } else {
                            Color::Red
                        };

                        ListItem::new(Line::from(vec![
                            Span::raw("  "),
                            Span::styled(&tool.name, Style::default().fg(Color::Cyan)),
                            Span::raw(" → "),
                            Span::styled(&tool.status, Style::default().fg(color)),
                            Span::raw(" ("),
                            Span::styled(&tool.output_summary, Style::default().fg(Color::Gray)),
                            Span::raw(")"),
                        ]))
                    })
                    .collect();

                let tool_list = List::new(tool_items)
                    .block(Block::default().borders(Borders::ALL).title("Tool Executions").border_style(Style::default().fg(Color::DarkGray)));

                f.render_widget(tool_list, chunks[2]);
            } else {
                let empty = Paragraph::new("  No tools executed yet")
                    .block(Block::default().borders(Borders::ALL).title("Tool Executions").border_style(Style::default().fg(Color::DarkGray)));
                f.render_widget(empty, chunks[2]);
            }

            // Input
            let input_text = if self.input_buffer.is_empty() {
                "Type your message... (Ctrl+Q to quit, Ctrl+L to clear)"
            } else {
                &self.input_buffer
            };

            let input = Paragraph::new(Line::from(vec![
                Span::styled("> ", Style::default().fg(Color::Green)),
                Span::styled(input_text, Style::default().fg(Color::White)),
            ]))
                .block(Block::default().borders(Borders::ALL).title("Input").border_style(Style::default().fg(Color::DarkGray)));

            f.render_widget(input, chunks[3]);
        })?;

        Ok(())
    }
}

impl Drop for ClaudeCodeUI {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}
