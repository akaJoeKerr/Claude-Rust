//! Modern interactive UI with chat interface, workflow display, and config management
//! Features: Simple chat window, Clear workflow visualization, Model/API config editor

use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame,
};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, Stdout};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use crate::types::{Config, message::Message};

// UI state management
#[derive(Clone)]
pub enum UIState {
    Chat,
    Workflow,
    ConfigEditor,
    ModelEditor,
    ApiKeyEditor,
}

#[derive(Clone)]
struct ChatMessage {
    role: String,
    content: String,
    timestamp: String,
}

#[derive(Clone)]
struct WorkflowStep {
    step: String,
    status: String,
    duration: String,
    details: String,
}

pub struct ModernUI {
    terminal: ratatui::Terminal<CrosstermBackend<Stdout>>,
    state: UIState,
    messages: Vec<ChatMessage>,
    workflow_steps: Vec<WorkflowStep>,
    config: Arc<Config>,
    input_buffer: String,
    config_path: String,
}

impl ModernUI {
    pub fn new(config: Arc<Config>, config_path: String) -> anyhow::Result<Self> {
        // Initialize terminal
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = ratatui::Terminal::new(backend)?;

        Ok(Self {
            terminal,
            state: UIState::Chat,
            messages: Vec::new(),
            workflow_steps: Vec::new(),
            config,
            input_buffer: String::new(),
            config_path,
        })
    }

    pub fn add_message(&mut self, role: &str, content: &str) {
        let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.messages.push(ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            timestamp,
        });
    }

    pub fn set_state(&mut self, state: UIState) {
        self.state = state;
    }

    pub fn add_workflow_step(&mut self, step: &str, status: &str, duration: &str, details: &str) {
        self.workflow_steps.push(WorkflowStep {
            step: step.to_string(),
            status: status.to_string(),
            duration: duration.to_string(),
            details: details.to_string(),
        });
    }

    pub fn clear_workflow(&mut self) {
        self.workflow_steps.clear();
    }

    pub async fn run_interactive(&mut self) -> anyhow::Result<Option<String>> {
        let (tx, mut rx) = mpsc::channel(100);

        // Input handling task
        let input_tx = tx.clone();
        tokio::spawn(async move {
            loop {
                // Use non-blocking read with timeout
                let result = event::poll(std::time::Duration::from_millis(50));
                if result.unwrap_or(false) {
                    match event::read() {
                        Ok(Event::Key(key)) => {
                            // Only process key press events
                            if key.kind == KeyEventKind::Press {
                                let _ = input_tx.send(key).await;
                            }
                        }
                        _ => {}
                    }
                }
            }
        });

        loop {
            // Draw UI
            self.draw();

            // Handle events
            let key = rx.recv().await;
            if let Some(key) = key {
                if let Some(action) = self.handle_key_event(key) {
                    match action {
                        UIAction::Quit => break,
                        UIAction::Submit => {
                            if !self.input_buffer.trim().is_empty() {
                                let input = self.input_buffer.clone();
                                self.input_buffer.clear();
                                return Ok(Some(input));
                            }
                        }
                        UIAction::SwitchState(state) => {
                            self.state = state;
                        }
                        UIAction::Typing(char) => {
                            self.input_buffer.push(char);
                        }
                        UIAction::Backspace => {
                            self.input_buffer.pop();
                        }
                        _ => {}
                    }
                }
            }

            // Small sleep to prevent busy loop
            tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
        }

        Ok(None)
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> Option<UIAction> {
        match key.code {
            KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(UIAction::Quit)
            }
            KeyCode::Char('1') => Some(UIAction::SwitchState(UIState::Chat)),
            KeyCode::Char('2') => Some(UIAction::SwitchState(UIState::Workflow)),
            KeyCode::Char('3') => Some(UIAction::SwitchState(UIState::ConfigEditor)),
            KeyCode::Char('4') => Some(UIAction::SwitchState(UIState::ModelEditor)),
            KeyCode::Char('5') => Some(UIAction::SwitchState(UIState::ApiKeyEditor)),
            KeyCode::Enter => Some(UIAction::Submit),
            KeyCode::Char(c) => Some(UIAction::Typing(c)),
            KeyCode::Backspace => Some(UIAction::Backspace),
            _ => None,
        }
    }

    fn draw(&mut self) {
        // Render different views based on state
        let state = self.state.clone();
        let messages = self.messages.clone();
        let workflow_steps = self.workflow_steps.clone();
        let config = self.config.clone();
        let input_buffer = self.input_buffer.clone();
        let config_path = self.config_path.clone();
        
        let _ = self.terminal.draw(|f| {
            Self::render_ui_internal(f, state, messages, workflow_steps, config, input_buffer, config_path);
        });
    }

    // Static render method to avoid borrowing issues
    fn render_ui_internal(
        f: &mut Frame,
        state: UIState,
        messages: Vec<ChatMessage>,
        workflow_steps: Vec<WorkflowStep>,
        config: Arc<Config>,
        input_buffer: String,
        config_path: String,
    ) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(0),    // Main content
                Constraint::Length(3), // Input area
            ])
            .split(f.size());

        // Header
        Self::render_header(f, chunks[0], state.clone());

        // Main content based on state
        match state {
            UIState::Chat => Self::render_chat(f, chunks[1], messages),
            UIState::Workflow => Self::render_workflow(f, chunks[1], workflow_steps),
            UIState::ConfigEditor => Self::render_config_editor(f, chunks[1], config.clone()),
            UIState::ModelEditor => Self::render_model_editor(f, chunks[1], config.clone()),
            UIState::ApiKeyEditor => Self::render_api_key_editor(f, chunks[1], config.clone(), config_path),
        }

        // Input area
        Self::render_input(f, chunks[2], input_buffer);
    }

    // Static render methods to avoid borrowing issues
    fn render_header(f: &mut Frame, area: Rect, state: UIState) {
        let title = Line::from(vec![
            Span::styled("🃏 Joker ", Style::default().fg(Color::Magenta).add_modifier(ratatui::style::Modifier::BOLD)),
            Span::styled("| ", Style::default().fg(Color::DarkGray)),
            Span::styled(Self::state_text(&state), Style::default().fg(Color::Cyan)),
            Span::styled(" | ", Style::default().fg(Color::DarkGray)),
            Span::styled("[1]💬 ", Style::default().fg(Color::Cyan)),
            Span::styled("[2]⚡ ", Style::default().fg(Color::Yellow)),
            Span::styled("[3]⚙️  ", Style::default().fg(Color::Green)),
            Span::styled("[4]🤖  ", Style::default().fg(Color::Blue)),
            Span::styled("[5]🔑  ", Style::default().fg(Color::Red)),
            Span::styled("[Ctrl+Q]退出", Style::default().fg(Color::Gray)),
        ]);

        let header = Paragraph::new(vec![title])
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Magenta))
                    .border_type(ratatui::widgets::BorderType::Rounded),
            )
            .alignment(Alignment::Left)
            .style(Style::default().bg(Color::Rgb(20, 20, 40)));

        f.render_widget(header, area);
    }

    fn state_text(state: &UIState) -> &'static str {
        match state {
            UIState::Chat => "💬 对话",
            UIState::Workflow => "⚡ 工作流",
            UIState::ConfigEditor => "⚙️  配置",
            UIState::ModelEditor => "🤖 模型",
            UIState::ApiKeyEditor => "🔑 API密钥",
        }
    }

    fn render_chat(f: &mut Frame, area: Rect, messages: Vec<ChatMessage>) {
        let items: Vec<ListItem> = messages
            .iter()
            .map(|msg| {
                let (icon, role_color) = if msg.role == "user" {
                    ("👤 ", Color::Cyan)
                } else if msg.role == "assistant" {
                    ("🤖 ", Color::Green)
                } else if msg.role == "system" {
                    ("⚙️  ", Color::Yellow)
                } else {
                    ("📝 ", Color::Magenta)
                };

                let content_style = Style::default().fg(Color::White);

                // Wrap content
                let display_content = if msg.content.len() > 80 {
                    format!("{}...", &msg.content[..77])
                } else {
                    msg.content.clone()
                };

                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled(format!("{} {} ", msg.timestamp, icon), Style::default()),
                        Span::styled(&msg.role, Style::default().fg(role_color).add_modifier(ratatui::style::Modifier::BOLD)),
                    ]),
                    Line::from(vec![Span::styled(display_content, content_style)]),
                ])
            })
            .collect();

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" 💬 对话历史 ")
                    .title_style(Style::default().fg(Color::Cyan).add_modifier(ratatui::style::Modifier::BOLD))
                    .border_style(Style::default().fg(Color::DarkGray))
                    .border_type(ratatui::widgets::BorderType::Rounded),
            )
            .style(Style::default().bg(Color::Rgb(12, 12, 18)));

        f.render_widget(list, area);
    }

    fn render_workflow(f: &mut Frame, area: Rect, workflow_steps: Vec<WorkflowStep>) {
        let items: Vec<ListItem> = workflow_steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let status_style = match step.status.as_str() {
                    "✓" | "success" => Style::default().fg(Color::Green),
                    "✗" | "error" => Style::default().fg(Color::Red),
                    "⏳" | "pending" => Style::default().fg(Color::Yellow),
                    _ => Style::default().fg(Color::White),
                };

                ListItem::new(Line::from(vec![
                    Span::styled(format!("{}.", i + 1), Style::default().fg(Color::DarkGray)),
                    Span::raw(" "),
                    Span::styled(&step.step, Style::default().add_modifier(ratatui::style::Modifier::BOLD)),
                    Span::raw(" "),
                    Span::styled(&step.status, status_style),
                    Span::raw(" ("),
                    Span::styled(&step.duration, Style::default().fg(Color::DarkGray)),
                    Span::raw(")"),
                    Span::raw("\n"),
                    Span::styled(format!("  └─ {}", step.details), Style::default().fg(Color::DarkGray)),
                ]))
            })
            .collect();

        if items.is_empty() {
            let empty = ListItem::new(Line::from(vec![
                Span::styled("No workflow steps yet", Style::default().fg(Color::DarkGray)),
            ]));
            
            let list = List::new(vec![empty])
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title("🔄 Workflow Steps")
                        .border_style(Style::default().fg(Color::Yellow)),
                );
            
            f.render_widget(list, area);
        } else {
            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title("🔄 Workflow Steps")
                        .border_style(Style::default().fg(Color::Yellow)),
                );

            f.render_widget(list, area);
        }
    }

    fn render_config_editor(f: &mut Frame, area: Rect, config: Arc<Config>) {
        let config_text = format!(
            "[api]\nbase_url = {}\napi_key = {}\nmodel = {}\n\n[permissions]\nmode = {}",
            config.api.base_url.as_deref().unwrap_or("Not configured"),
            config.api.api_key.as_deref().unwrap_or("Not configured"),
            config.api.model.as_deref().unwrap_or("Not configured"),
            config.permissions.mode.as_deref().unwrap_or("default")
        );

        let paragraph = Paragraph::new(vec![Line::from(config_text)])
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("⚙️ Current Configuration")
                    .border_style(Style::default().fg(Color::Cyan)),
            );

        f.render_widget(paragraph, area);
    }

    fn render_model_editor(f: &mut Frame, area: Rect, config: Arc<Config>) {
        let current_model = config
            .api
            .model
            .as_deref()
            .unwrap_or("Not configured");

        let model_info = vec![
            Line::from(vec![
                Span::styled("Current Model: ", Style::default().fg(Color::White)),
                Span::styled(current_model, Style::default().fg(Color::Cyan).add_modifier(ratatui::style::Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Popular Models: ", Style::default().fg(Color::Yellow).add_modifier(ratatui::style::Modifier::BOLD)),
            ]),
            Line::from("  • claude-3-5-sonnet-20241022"),
            Line::from("  • claude-3-5-haiku-20241022"),
            Line::from("  • gpt-4-turbo-preview"),
            Line::from("  • minimax/minimax-m2.5:free"),
            Line::from("  • qwen/qwen3.6-plus:free"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Instructions: ", Style::default().fg(Color::Green)),
                Span::styled("Edit the config.toml file to change model", Style::default().fg(Color::White)),
            ]),
        ];

        let paragraph = Paragraph::new(model_info)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("🤖 Model Configuration")
                    .border_style(Style::default().fg(Color::Cyan)),
            );

        f.render_widget(paragraph, area);
    }

    fn render_api_key_editor(f: &mut Frame, area: Rect, config: Arc<Config>, config_path: String) {
        let api_key = config
            .api
            .api_key
            .as_deref()
            .unwrap_or("Not configured");

        let masked_key = if api_key.len() > 8 {
            format!("{}****{}", &api_key[..4], &api_key[api_key.len()-4..])
        } else {
            "****".to_string()
        };

        let api_info = vec![
            Line::from(vec![
                Span::styled("API Key: ", Style::default().fg(Color::White)),
                Span::styled(&masked_key, Style::default().fg(Color::Green)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Status: ", Style::default().fg(Color::White)),
                Span::styled(
                    if api_key != "Not configured" {
                        "✓ Configured"
                    } else {
                        "✗ Not configured"
                    },
                    Style::default().fg(Color::Yellow),
                ),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Config File: ", Style::default().fg(Color::White)),
                Span::styled(&config_path, Style::default().fg(Color::Cyan)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Instructions: ", Style::default().fg(Color::Green)),
                Span::styled("To update API key, edit config.toml file", Style::default().fg(Color::White)),
            ]),
        ];

        let paragraph = Paragraph::new(api_info)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("🔑 API Key Configuration")
                    .border_style(Style::default().fg(Color::Cyan)),
            );

        f.render_widget(paragraph, area);
    }

    fn render_input(f: &mut Frame, area: Rect, input_buffer: String) {
        let input_line = if input_buffer.is_empty() {
            "💭 输入消息... (按Enter发送, Ctrl+Q退出)"
        } else {
            &input_buffer
        };

        let paragraph = Paragraph::new(vec![Line::from(vec![
            Span::styled("🎩 ", Style::default().fg(Color::Magenta).add_modifier(ratatui::style::Modifier::BOLD)),
            Span::styled(input_line, Style::default().fg(Color::White)),
            (if !input_buffer.is_empty() {
                 Span::raw("█")
             } else {
                 Span::raw(" ")
             }).style(Style::default().fg(Color::Cyan).add_modifier(ratatui::style::Modifier::BOLD)),
        ])])
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" 📥 输入框 ")
                    .title_style(Style::default().fg(Color::Magenta).add_modifier(ratatui::style::Modifier::BOLD))
                    .border_style(Style::default().fg(Color::DarkGray))
                    .border_type(ratatui::widgets::BorderType::Rounded),
            )
            .style(Style::default().bg(Color::Rgb(15, 15, 20)))
            .wrap(Wrap { trim: true })
            .alignment(Alignment::Left);

        f.render_widget(paragraph, area);
    }
}

impl Drop for ModernUI {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen
        );
    }
}

enum UIAction {
    Quit,
    Submit,
    SwitchState(UIState),
    Typing(char),
    Backspace,
}
