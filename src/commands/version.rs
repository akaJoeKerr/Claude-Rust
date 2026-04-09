//! Version Command
//!
//! Displays information about the current claude-rs installation including
//! version number, build information, and system details.

use clap::Args;
use crate::command::{Command, CommandContext, CommandResult, CommandError, CommandCategory};

/// Version command implementation with clap args
#[derive(Args, Debug, Clone)]
#[command(name = "version", about = "Display version and build information")]
pub struct VersionCommand {
    /// Show detailed build information
    #[clap(short = 'b', long)]
    pub show_build: bool,

    /// Show dependency versions
    #[clap(short = 'd', long)]
    pub show_deps: bool,

    /// Show system information
    #[clap(short = 's', long)]
    pub show_system: bool,
}

impl VersionCommand {
    /// Create a new version command
    pub fn new() -> Self {
        Self {
            show_build: false,
            show_deps: false,
            show_system: false,
        }
    }

    /// Get version information as structured data
    fn get_version_info(&self) -> serde_json::Value {
        let rust_version = match rustc_version::version() {
            Ok(v) => v.to_string(),
            Err(_) => match rustc_version::version_meta() {
                Ok(meta) => meta.semver.to_string(),
                Err(_) => "unknown".to_string(),
            },
        };

        serde_json::json!({
            "name": "joker",
            "version": env!("CARGO_PKG_VERSION"),
            "description": env!("CARGO_PKG_DESCRIPTION"),
            "authors": env!("CARGO_PKG_AUTHORS"),
            "repository": env!("CARGO_PKG_REPOSITORY"),
            "rust_version": rust_version,
            "build_info": self.get_build_info(),
            "dependencies": if self.show_deps { Some(self.get_dependency_info()) } else { None },
            "system": if self.show_system { Some(self.get_system_info()) } else { None },
        })
    }

    /// Get build information
    fn get_build_info(&self) -> serde_json::Value {
        let target = if cfg!(target_os = "windows") {
            "x86_64-pc-windows-msvc"
        } else if cfg!(target_os = "linux") {
            "x86_64-unknown-linux-gnu"
        } else if cfg!(target_os = "macos") {
            "x86_64-apple-darwin"
        } else {
            "unknown"
        };

        serde_json::json!({
            "profile": option_env!("PROFILE").unwrap_or("release"),
            "target": target,
            "opt_level": option_env!("OPT_LEVEL").unwrap_or("3"),
            "debug_assertions": cfg!(debug_assertions),
        })
    }

    /// Get dependency information
    fn get_dependency_info(&self) -> serde_json::Value {
        serde_json::json!({
            "tokio": option_env!("CARGO_PKG_VERSION_TOKIO").unwrap_or("unknown"),
            "serde": option_env!("CARGO_PKG_VERSION_SERDE").unwrap_or("unknown"),
            "anyhow": option_env!("CARGO_PKG_VERSION_ANYHOW").unwrap_or("unknown"),
            "tracing": option_env!("CARGO_PKG_VERSION_TRACING").unwrap_or("unknown"),
            "axum": option_env!("CARGO_PKG_VERSION_AXUM").unwrap_or("unknown"),
            "git2": "0.18",
            "crossterm": "latest",
            "ratatui": "latest",
        })
    }

    /// Get system information
    fn get_system_info(&self) -> serde_json::Value {
        let info = os_info::get();
        serde_json::json!({
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "family": std::env::consts::FAMILY,
            "os_info": format!("{} {}", info.os_type(), info.version()),
        })
    }
}

impl Default for VersionCommand {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Command for VersionCommand {
    fn name(&self) -> &'static str {
        "version"
    }

    fn description(&self) -> &'static str {
        "Display version and build information"
    }

    fn category(&self) -> CommandCategory {
        CommandCategory::General
    }

    async fn execute(&self, _ctx: &CommandContext) -> Result<CommandResult, CommandError> {
        let info = self.get_version_info();

        let mut output = vec![
            format!("joker {}", info["version"].as_str().unwrap_or("unknown")),
            format!("{}", info["description"].as_str().unwrap_or("")),
        ];

        if self.show_build {
            output.push(String::new());
            output.push("Build Information:".to_string());
            let build = &info["build_info"];
            output.push(format!("  Profile: {}", build["profile"].as_str().unwrap_or("unknown")));
            output.push(format!("  Target: {}", build["target"].as_str().unwrap_or("unknown")));
            output.push(format!("  Optimization: {}", build["opt_level"].as_str().unwrap_or("unknown")));
            output.push(format!("  Rust Version: {}", info["rust_version"].as_str().unwrap_or("unknown")));
        }

        if self.show_deps {
            output.push(String::new());
            output.push("Dependencies:".to_string());
            if let Some(deps) = info["dependencies"].as_object() {
                for (name, version) in deps {
                    if name != "crossterm" && name != "ratatui" {
                        output.push(format!("  {}: {}", name, version.as_str().unwrap_or("unknown")));
                    }
                }
            }
        }

        if self.show_system {
            output.push(String::new());
            output.push("System:".to_string());
            let sys = &info["system"];
            output.push(format!("  OS: {}", sys["os"].as_str().unwrap_or("unknown")));
            output.push(format!("  Architecture: {}", sys["arch"].as_str().unwrap_or("unknown")));
            output.push(format!("  OS Info: {}", sys["os_info"].as_str().unwrap_or("unknown")));
        }

        let message = output.join("\n");

        Ok(CommandResult::success_with_data(
            message,
            info,
        ))
    }

    fn input_schema(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "type": "object",
            "properties": {
                "show_build": {
                    "type": "boolean",
                    "description": "Show detailed build information"
                },
                "show_deps": {
                    "type": "boolean", 
                    "description": "Show dependency versions"
                },
                "show_system": {
                    "type": "boolean",
                    "description": "Show system information"
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_version_basic() {
        let cmd = VersionCommand::new();
        assert_eq!(cmd.name(), "version");
        assert_eq!(cmd.description(), "Display version and build information");
    }

    #[test]
    fn test_version_builders() {
        let cmd = VersionCommand::new()
            .show_build()
            .show_deps()
            .show_system();

        assert!(cmd.show_build);
        assert!(cmd.show_deps);
        assert!(cmd.show_system);
    }

    #[test]
    fn test_version_info_structure() {
        let cmd = VersionCommand::new();
        let info = cmd.get_version_info();

        assert!(info["name"].is_string());
        assert!(info["version"].is_string());
        assert!(info["build_info"].is_object());
    }
}
