//! Help command for displaying command help
//!
//! Provides comprehensive help information for commands and features.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};

/// Help command implementation
#[derive(Args, Debug, Clone)]
pub struct HelpCommand {
    /// Command name to get help for (if any)
    #[arg(short, long, value_name = "COMMAND")]
    pub command_name: Option<String>,

    /// Show all commands
    #[arg(short, long)]
    pub all: bool,
}

impl HelpCommand {
    pub fn new() -> Self {
        Self {
            command_name: None,
            all: false,
        }
    }

    pub fn with_command(mut self, name: impl Into<String>) -> Self {
        self.command_name = Some(name.into());
        self
    }

    pub fn show_all(mut self) -> Self {
        self.all = true;
        self
    }
}

impl Default for HelpCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for HelpCommand {
    fn name(&self) -> &'static str {
        "help"
    }

    fn description(&self) -> &'static str {
        "Display help information for commands and features"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        if let Some(ref cmd_name) = self.command_name {
            self.show_command_help(ctx, cmd_name)
        } else {
            self.show_general_help(ctx)
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude help",
            "claude help commit",
            "claude help --all",
        ]
    }
}

impl HelpCommand {
    fn show_general_help(&self, _ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let mut sections: Vec<String> = Vec::new();
        sections.push("Claude.rs - Terminal AI Assistant".to_string());
        sections.push(String::new());
        sections.push("Usage:".to_string());
        sections.push("  claude [OPTIONS] <query>".to_string());
        sections.push("  claude <COMMAND> [ARGS]".to_string());
        sections.push(String::new());
        sections.push("Commands:".to_string());
        sections.push("  init          - Initialize a Claude.rs project".to_string());
        sections.push("  version       - Show version and build information".to_string());
        sections.push("  commit        - Create a git commit".to_string());
        sections.push("  review        - Review code changes".to_string());
        sections.push("  brief         - Show project overview".to_string());
        sections.push("  advisor       - Get coding guidance".to_string());
        sections.push("  file          - File operations".to_string());
        sections.push("  status        - Show git status".to_string());
        sections.push("  config        - Manage configuration".to_string());
        sections.push("  diff          - Show file changes".to_string());
        sections.push("  help          - Show this help message".to_string());
        sections.push(String::new());
        sections.push("Options:".to_string());
        sections.push("  -i, --interactive  Interactive CLI mode".to_string());
        sections.push("  -q, --query        Single query mode".to_string());
        sections.push("  -m, --mode         Permission mode (ask, default, etc.)".to_string());
        sections.push("  --retry            Enable error retry".to_string());
        sections.push("  --cleanup          Auto-cleanup worktrees".to_string());
        sections.push("  --load-agents      Load custom agents".to_string());
        sections.push(String::new());
        sections.push("Use 'claude help <command>' for command-specific help.".to_string());

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn show_command_help(&self, _ctx: &CommandContext, command_name: &str) -> Result<CommandResult, CommandError> {
        let commands = vec![
            ("init", "Initialize a Claude.rs project with configuration and git integration"),
            ("version", "Display version and build information"),
            ("commit", "Stage files and create a git commit"),
            ("review", "Review code changes and provide feedback"),
            ("brief", "Show project overview and status summary"),
            ("advisor", "Get coding guidance and best practice suggestions"),
            ("file", "File operations and workspace information"),
            ("status", "Show git repository status and changes"),
            ("config", "Manage Claude.rs configuration settings"),
            ("diff", "Show file changes between commits, branches, or working tree"),
            ("help", "Display help information for commands and features"),
        ];

        if let Some((desc, _examples)) = commands.iter().find(|(name, _)| *name == command_name) {
            let mut sections: Vec<String> = Vec::new();
            sections.push(format!("Command: {}", command_name));
            sections.push(format!("Description: {}", desc));
            sections.push(String::new());
            sections.push("Examples:".to_string());
            sections.push(format!("  claude {}", command_name));

            Ok(CommandResult::success(sections.join("\n")))
        } else {
            Ok(CommandResult::failed(format!("Unknown command: {}", command_name)))
        }
    }
}
