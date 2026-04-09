//! Terminal UI (TUI) using ratatui

use crate::types::{message::*, Message};
use crate::tool_executor::ToolCallResult;
use crate::tui_permission_dialog::PermissionDialog;
pub use crate::tui_tools::{PermissionDialogResult, render_permission_dialog, render_tool_results};
use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io::{self, Stdout};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

/// TUI application
pub struct TuiApp {
    messages: Vec<MessageLine>,
    input: String,
    should_quit: bool,
    sender: mpsc::Sender<TuiEvent>,
    receiver: Option<mpsc::Receiver<TuiEvent>>,
    tool_results: Vec<ToolCallResult>,
    active_permission_dialog: Option<PermissionDialog>,
}

#[derive(Clone, Debug)]
pub enum TuiEvent {
    Input(String),
    Quit,
    AddMessage(String),
}

#[derive(Clone, Debug)]
struct MessageLine {
    role: String,
    content: String,
    timestamp: String,
}

impl TuiApp {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();

        Self {
            messages: Vec::new(),
            input: String::new(),
            should_quit: false,
            sender,
            receiver: Some(receiver),
            tool_results: Vec::new(),
            active_permission_dialog: None,
        }
    }

    pub fn run(&mut self) -> Result<()> {
        // Setup terminal
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        // Clone sender for input thread
        let sender_clone = self.sender.clone();

        // Spawn input thread
        thread::spawn(move || {
            let mut raw = true;
            loop {
                if let Event::Key(key) = event::read().unwrap() {
                    if key.kind == KeyEventKind::Press {
                        match key.code {
                            KeyCode::Char(c) => {
                                sender_clone.send(TuiEvent::Input(c.to_string())).unwrap();
                            }
                            KeyCode::Enter => {
                                sender_clone
                                    .send(TuiEvent::Input('\n'.to_string()))
                                    .unwrap();
                            }
                            KeyCode::Backspace => {
                                sender_clone
                                    .send(TuiEvent::Input('\x08'.to_string()))
                                    .unwrap();
                            }
                            KeyCode::Esc | KeyCode::Char('q') => {
                                sender_clone.send(TuiEvent::Quit).unwrap();
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        // Main loop
        while !self.should_quit {
            terminal.draw(|f| self.draw(f))?;

            // Handle events
            let events: Vec<TuiEvent> = if let Some(ref rx) = self.receiver {
                let mut events = Vec::new();
                while let Ok(event) = rx.try_recv() {
                    events.push(event);
                    if events.len() > 10 {
                        break;
                    }
                }
                events
            } else {
                Vec::new()
            };

            for event in events {
                match event {
                    TuiEvent::Input(c) => self.handle_input(c),
                    TuiEvent::Quit => self.should_quit = true,
                    TuiEvent::AddMessage(msg) => self.add_message("system", msg),
                }
            }

            thread::sleep(Duration::from_millis(16)); // ~60 FPS
        }

        // Cleanup
        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen
        )?;

        Ok(())
    }

    fn handle_input(&mut self, c: String) {
        match c.as_str() {
            "\n" => {
                if !self.input.is_empty() {
                    let input = self.input.clone();
                    self.add_message("user", input);
                    self.input.clear();
                }
            }
            "\x08" | "\x7f" => {
                self.input.pop();
            }
            s if s.len() == 1 => {
                self.input.push_str(s);
            }
            _ => {}
        }
    }

    fn add_message(&mut self, role: impl Into<String>, content: impl Into<String>) {
        let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.messages.push(MessageLine {
            role: role.into(),
            content: content.into(),
            timestamp,
        });
    }

    fn draw(&self, f: &mut Frame) {
        // If permission dialog is active, render only that
        if let Some(ref dialog) = self.active_permission_dialog {
            render_permission_dialog(
                f,
f.area(),
                &dialog.tool_name,
                &dialog.input,
                &dialog.reason,
            );
            return;
        }

        // Split for messages, tool results, and input
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),   // Messages
                Constraint::Length(if self.tool_results.is_empty() { 0 } else { 8 }), // Tool results
                Constraint::Length(3), // Input
            ])
            .split(f.area());

        // Draw messages
        let messages: Vec<ListItem> = self
            .messages
            .iter()
            .map(|msg| {
                let style = match msg.role.as_str() {
                    "user" => Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                    "assistant" => Style::default()
                        .fg(Color::Green),
                    "system" => Style::default()
                        .fg(Color::Yellow),
                    _ => Style::default(),
                };

                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("[{}] ", msg.timestamp),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("{}: ", msg.role.to_uppercase()),
                        style,
                    ),
                    Span::styled(&msg.content, Style::default()),
                ]))
            })
            .collect();

        let messages_list = List::new(messages)
            .block(Block::default().borders(Borders::ALL).title("Messages"));

        f.render_widget(messages_list, chunks[0]);

        // Draw tool results if present
        if !self.tool_results.is_empty() {
            render_tool_results(f, chunks[1], &self.tool_results);
        }

        // Draw input
        let input_widget = Paragraph::new(self.input.as_str())
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Input (Press Enter to send, 'q' to quit)"),
            )
            .wrap(Wrap { trim: true });

        f.render_widget(input_widget, chunks[2]);
    }

    // Public method to send messages externally
    pub fn send_message(&mut self, content: String) {
        self.add_message("assistant", content);
    }

    // Public method to update tool results
    pub fn set_tool_results(&mut self, results: Vec<ToolCallResult>) {
        self.tool_results = results;
    }

    // Public method to show permission dialog
    pub fn show_permission_dialog(&mut self, dialog: PermissionDialog) {
        self.active_permission_dialog = Some(dialog);
    }

    // Public method to hide permission dialog
    pub fn hide_permission_dialog(&mut self) {
        self.active_permission_dialog = None;
    }

    // Get current permission dialog
    pub fn get_permission_dialog(&self) -> Option<&PermissionDialog> {
        self.active_permission_dialog.as_ref()
    }
}

impl Default for TuiApp {
    fn default() -> Self {
        Self::new()
    }
}
