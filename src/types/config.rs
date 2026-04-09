//! Configuration types

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Main configuration file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub api: ApiConfig,
    pub ui: UIConfig,
    pub permissions: PermissionConfig,
    pub tools: ToolsConfig,
}

/// API configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    /// Multiple API keys for rotation (supports auto-switching on quota errors)
    pub api_keys: Option<Vec<String>>,
    pub model: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            base_url: None,
            api_key: None,
            api_keys: None,
            model: Some("claude-3-5-sonnet-20241022".to_string()),
            max_tokens: Some(8192),
            temperature: Some(0.0),
        }
    }
}

/// UI/TUI configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UIConfig {
    pub theme: Option<String>,
    pub verbose: Option<bool>,
    pub max_history_lines: Option<usize>,
}

impl Default for UIConfig {
    fn default() -> Self {
        Self {
            theme: None,
            verbose: Some(false),
            max_history_lines: Some(100),
        }
    }
}

/// Permission configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionConfig {
    pub mode: Option<String>,
    pub always_allow: Option<Vec<String>>,
    pub always_deny: Option<Vec<String>>,
    pub always_ask: Option<Vec<String>>,
}

impl Default for PermissionConfig {
    fn default() -> Self {
        Self {
            mode: Some("default".to_string()),
            always_allow: Some(Vec::new()),
            always_deny: Some(Vec::new()),
            always_ask: Some(Vec::new()),
        }
    }
}

/// Tool-specific configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolsConfig {
    pub bash: BashConfig,
    pub file: FileConfig,
    pub search: SearchConfig,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            bash: BashConfig::default(),
            file: FileConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

/// Bash tool configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BashConfig {
    pub shell: Option<String>,
    pub timeout_seconds: Option<u64>,
}

impl Default for BashConfig {
    fn default() -> Self {
        Self {
            shell: None, // Auto-detect
            timeout_seconds: Some(30),
        }
    }
}

/// File tool configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileConfig {
    pub max_file_size_bytes: Option<u64>,
    
    pub max_read_tokens: Option<usize>,
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            max_file_size_bytes: Some(10 * 1024 * 1024), // 10MB
            max_read_tokens: Some(200_000),
        }
    }
}

/// Search tool configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchConfig {
    pub max_results: Option<usize>,
    pub max_search_duration_ms: Option<u64>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            max_results: Some(50),
            max_search_duration_ms: Some(5000),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api: ApiConfig::default(),
            ui: UIConfig::default(),
            permissions: PermissionConfig::default(),
            tools: ToolsConfig::default(),
        }
    }
}

pub fn load_config() -> anyhow::Result<Config> {
    let config_path = config_path();

    if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)?;
        Ok(toml::from_str(&content)?)
    } else {
        Ok(Config::default())
    }
}

pub fn config_path() -> PathBuf {
    // Get the executable directory
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe_path
        .parent()
        .unwrap_or_else(|| Path::new("."));

    exe_dir.join("config.toml")
}

pub fn ensure_config_dir() -> anyhow::Result<PathBuf> {
    // Get the executable directory
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe_path
        .parent()
        .unwrap_or_else(|| Path::new("."));

    // No directory creation needed for single file in exe dir
    Ok(exe_dir.to_path_buf())
}
