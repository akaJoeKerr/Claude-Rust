//! Config command for managing Joker configuration
//!
//! Provides configuration management including setting, getting,
//! and validating configuration values.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};
use std::path::{Path, PathBuf};
use crate::types::config::load_config;
use crate::types::Config;

/// Config command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "config", about = "Manage Claude.rs configuration")]
pub struct ConfigCommand {
    /// Operation to perform
    #[clap(subcommand)]
    pub operation: ConfigOperation,

    /// Show current configuration
    #[clap(short, long)]
    pub show: bool,

    /// Get specific configuration value
    #[clap(short, long, value_name = "KEY")]
    pub get: Option<String>,

    /// Set configuration value
    #[clap(short = 'S', long, value_name = "KEY=VALUE")]
    pub set: Option<String>,

    /// Validate configuration
    #[clap(long)]
    pub validate: bool,
}

impl ConfigCommand {
    pub fn new() -> Self {
        Self {
            operation: ConfigOperation::List,
            show: false,
            get: None,
            set: None,
            validate: false,
        }
    }
}

#[derive(clap::Subcommand, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigOperation {
    /// List all configuration values
    List,
    /// Reset configuration to defaults
    Reset,
    /// Show configuration file location
    Location,
    /// Validate configuration
    Validate,
}

impl Default for ConfigCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for ConfigCommand {
    fn name(&self) -> &'static str {
        "config"
    }

    fn description(&self) -> &'static str {
        "Manage Claude.rs configuration settings"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::System
    }

    async fn execute(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        // Handle subcommands first
        if self.operation != ConfigOperation::List {
            return match self.operation {
                ConfigOperation::List => self.list_config(ctx),
                ConfigOperation::Reset => self.reset_config(ctx),
                ConfigOperation::Location => self.config_location(ctx),
                ConfigOperation::Validate => self.validate_config(ctx),
            };
        }

        // Handle flags
        if self.show || (self.get.is_none() && self.set.is_none() && !self.validate) {
            self.show_config(ctx)
        } else if let Some(key) = &self.get {
            self.get_config_value(ctx, key)
        } else if let Some(value) = &self.set {
            self.set_config_value(ctx, value)
        } else if self.validate {
            self.validate_config(ctx)
        } else {
            self.show_config(ctx)
        }
    }

    fn examples(&self) -> Vec<&'static str> {
        vec![
            "claude config --show",
            "claude config get api.model",
            "claude config set api.model=claude-3-5-sonnet",
            "claude config reset",
            "claude config validate",
            "claude config location",
        ]
    }
}

impl ConfigCommand {
    fn show_config(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let config = &ctx.config;

        let mut sections = Vec::new();
        sections.push("Current Configuration:".to_string());
        sections.push(String::new());

        // API configuration
        sections.push("[api]".to_string());
        sections.push(format!("  api_key: {}", mask_api_key(&config.api.api_key)));
        sections.push(format!("  model: {}", config.api.model.as_deref().unwrap_or("<not set>")));
        sections.push(format!("  max_tokens: {}", config.api.max_tokens.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string())));
        sections.push(format!("  temperature: {}", config.api.temperature.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string())));
        sections.push(String::new());

        // Permissions configuration
        sections.push("[permissions]".to_string());
        sections.push(format!("  mode: {}", config.permissions.mode.as_deref().unwrap_or("default")));
        sections.push(format!("  always_allow: {:?}", config.permissions.always_deny.as_ref().unwrap_or(&vec![])));

        if let Some(ask) = &config.permissions.always_ask {
            sections.push(format!("  always_ask: {:?}", ask));
        }

        sections.push(String::new());

        // Location
        sections.push(format!("Config location: {}", get_config_path().display()));

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn list_config(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let config = &ctx.config;

        let mut all_settings = Vec::new();

        // Collect API settings
        all_settings.push(("api.api_key", mask_api_key(&config.api.api_key)));
        all_settings.push(("api.model", config.api.model.as_deref().unwrap_or("<not set>").to_string()));
        all_settings.push(("api.max_tokens", config.api.max_tokens.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string())));
        all_settings.push(("api.temperature", config.api.temperature.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string())));

        // Collect permission settings
        all_settings.push(("permissions.mode", config.permissions.mode.as_deref().unwrap_or("default").to_string()));

        // Create formatted output
        let mut sections = Vec::new();
        sections.push("All Configuration Settings:".to_string());
        sections.push(String::new());

        for (key, value) in &all_settings {
            sections.push(format!("  {} = {}", key, value));
        }

        Ok(CommandResult::success(sections.join("\n")))
    }

    fn get_config_value(&self, ctx: &CommandContext, key: &str) -> Result<CommandResult, CommandError> {
        let parts: Vec<&str> = key.split('.').collect();

        let config = &ctx.config;

        let value = match parts.as_slice() {
            ["api", "api_key"] => mask_api_key(&config.api.api_key),
            ["api", "model"] => config.api.model.as_deref().unwrap_or("<not set>").to_string(),
            ["api", "max_tokens"] => config.api.max_tokens.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string()),
            ["api", "temperature"] => config.api.temperature.map(|t| t.to_string()).unwrap_or_else(|| "<not set>".to_string()),
            ["permissions", "mode"] => config.permissions.mode.as_deref().unwrap_or("default").to_string(),
            _ => return Err(CommandError::Validation(format!("Unknown configuration key: {}", key))),
        };

        Ok(CommandResult::success(format!("{} = {}", key, value)))
    }

    fn set_config_value(&self, ctx: &CommandContext, value: &str) -> Result<CommandResult, CommandError> {
        let parts: Vec<&str> = value.split('=').collect();
        if parts.len() != 2 {
            return Err(CommandError::Validation("Config value must be in format: KEY=VALUE".to_string()));
        }

        let key = parts[0];
        let key_parts: Vec<&str> = key.split('.').collect();
        let new_value = parts[1];

        // Validate different config values
        match key_parts.as_slice() {
            ["api", "model"] => {
                validate_model(new_value)?;
            }
            ["api", "max_tokens"] => {
                let tokens: usize = new_value.parse()
                    .map_err(|_| CommandError::Validation("max_tokens must be a number".to_string()))?;
                if tokens == 0 || tokens > 100000 {
                    return Err(CommandError::Validation("max_tokens must be between 1 and 100000".to_string()));
                }
            }
            ["api", "temperature"] => {
                let temp: f64 = new_value.parse()
                    .map_err(|_| CommandError::Validation("temperature must be a number".to_string()))?;
                if !(0.0..=2.0).contains(&temp) {
                    return Err(CommandError::Validation("temperature must be between 0.0 and 2.0".to_string()));
                }
            }
            ["permissions", "mode"] => {
                if !["default", "ask", "accept-edits", "bypass"].contains(&new_value) {
                    return Err(CommandError::Validation("Invalid permission mode. Use: default, ask, accept-edits, bypass".to_string()));
                }
            }
            _ => {
                return Err(CommandError::Validation(format!("Cannot set config key: {}", key)));
            }
        }

        // In a real implementation, we would save the new config to disk
        // For now, just show what would be set
        Ok(CommandResult::partial(
            format!("Would set {} = {}", key, new_value),
            vec!["Note: Config persistence not yet implemented".to_string()],
        ))
    }

    fn reset_config(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        // In a real implementation, reset to defaults
        Ok(CommandResult::partial(
            "Configuration reset to defaults",
            vec!["Note: Config persistence not yet implemented".to_string()],
        ))
    }

    fn config_location(&self, _ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let path = get_config_path();
        Ok(CommandResult::success(format!("Configuration file location:\n  {}", path.display())))
    }

    fn validate_config(&self, ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let config = &ctx.config;
        let mut issues = Vec::new();
        let mut warnings = Vec::new();

        // Check API key
        if config.api.api_key.is_none() || config.api.api_key.as_ref().map(|k| k.is_empty()).unwrap_or(true) {
            issues.push("API key not configured");
        }

        // Check model settings
        if config.api.max_tokens.map(|t| t == 0).unwrap_or(false) {
            issues.push("max_tokens is 0");
        }

        // Warn about high temperature
        if config.api.temperature.map(|t| t > 1.0).unwrap_or(false) {
            warnings.push("High temperature may lead to less predictable responses");
        }

        // Check permission mode
        if let Some(perm_mode) = config.permissions.mode.as_ref() {
            if perm_mode == "bypass" {
                warnings.push("Bypass mode disables all permission checks - use with caution");
            }
        }

        let issues_message = if issues.is_empty() {
            "Configuration valid".to_string()
        } else {
            format!("Configuration issues found:\n  {}", issues.join("\n  "))
        };

        let warnings_message = if warnings.is_empty() {
            String::new()
        } else {
            format!("\nWarnings:\n  {}", warnings.join("\n  "))
        };

        let full_message = format!("Validation Results:\n{}{}", issues_message, warnings_message);

        Ok(CommandResult::success_with_data(
            full_message,
            serde_json::json!({
                "valid": issues.is_empty(),
                "issues": issues,
                "warnings": warnings,
            }),
        ))
    }
}

fn get_config_path() -> PathBuf {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new("."));
    exe_dir.join("config.toml")
}

fn mask_api_key(api_key: &Option<String>) -> String {
    if let Some(key) = api_key {
        if key.is_empty() {
            "<not set>".to_string()
        } else if key.len() <= 8 {
            "<too short>".to_string()
        } else {
            format!("{}...{}", &key[..8], &key[key.len() - 4..])
        }
    } else {
        "<not set>".to_string()
    }
}

fn validate_model(model: &str) -> Result<(), CommandError> {
    let valid_patterns = [
        "claude-3-5-",
        "claude-3-",
        "claude-2-",
    ];

    if valid_patterns.iter().any(|pattern| model.starts_with(pattern)) {
        Ok(())
    } else {
        Err(CommandError::Validation(format!(
            "Invalid model: {}. Valid models start with: {}",
            model,
            valid_patterns.join(", ")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_operation_display() {
        assert_eq!(format!("{:?}", ConfigOperation::List), "List");
        assert_eq!(format!("{:?}", ConfigOperation::Reset), "Reset");
        assert_eq!(format!("{:?}", ConfigOperation::Location), "Location");
        assert_eq!(format!("{:?}", ConfigOperation::Validate), "Validate");
    }

    #[test]
    fn test_mask_api_key() {
        assert_eq!(mask_api_key(&None), "<not set>");
        assert_eq!(mask_api_key(&Some(String::new())), "");
        assert_eq!(mask_api_key(&Some("short".to_string())), "<too short>");
        assert_eq!(mask_api_key(&Some("sk-1234567890-abcdef".to_string())),
                   "sk-1234...cdef");
    }

    #[test]
    fn test_validate_model() {
        assert!(validate_model("claude-3-5-sonnet").is_ok());
        assert!(validate_model("claude-3-opus").is_ok());
        assert!(validate_model("gpt-4").is_err());
    }
}
