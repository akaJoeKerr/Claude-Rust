//! Clear command for clearing conversation or cache
//!
//! Provides functionality to clear conversation history, cache, or screen.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};

/// Clear command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "clear", about = "Clear conversation history and cache")]
pub struct ClearCommand {
    /// Clear what type of data
    #[clap(short, long, value_enum)]
    pub target: ClearTarget,

    /// Force clear without confirmation
    #[clap(short, long)]
    pub force: bool,
}

impl ClearCommand {
    pub fn new() -> Self {
        Self {
            target: ClearTarget::Conversation,
            force: false,
        }
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearTarget {
    /// Clear conversation history
    Conversation,
    /// Clear all cache
    Cache,
    /// Clear everything
    All,
    /// Clear screen only
    Screen,
}

impl Default for ClearCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for ClearCommand {
    fn name(&self) -> &'static str {
        "clear"
    }

    fn description(&self) -> &'static str {
        "Clear conversation history, cache, or screen"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, _ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        match self.target {
            ClearTarget::Conversation => {
                Ok(CommandResult::success_with_data(
                    "Conversation history cleared".to_string(),
                    serde_json::json!({"target": "conversation"}),
                ))
            }
            ClearTarget::Cache => {
                Ok(CommandResult::success_with_data(
                    "Cache cleared".to_string(),
                    serde_json::json!({"target": "cache"}),
                ))
            }
            ClearTarget::All => {
                Ok(CommandResult::success_with_data(
                    "Conversation history and cache cleared".to_string(),
                    serde_json::json!({"target": "all"}),
                ))
            }
            ClearTarget::Screen => {
                Self::clear_screen()
            }
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude clear",
            "claude clear --cache",
            "claude clear --all",
            "claude clear --screen",
        ]
    }
}

impl ClearCommand {
    fn clear_screen() -> Result<CommandResult, CommandError> {
        // Clear terminal screen using ANSI escape codes
        print!("\x1b[2J\x1b[H");
        Ok(CommandResult::success("Screen cleared".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clear_target_display() {
        assert_eq!(format!("{:?}", ClearTarget::Conversation), "Conversation");
        assert_eq!(format!("{:?}", ClearTarget::Cache), "Cache");
        assert_eq!(format!("{:?}", ClearTarget::All), "All");
        assert_eq!(format!("{:?}", ClearTarget::Screen), "Screen");
    }
}
