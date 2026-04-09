//! Plugin system - dynamic plugin loading

use crate::tools::ToolRegistry;
use crate::types::Tool;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub trait Plugin: Any + Send + Sync {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    fn description(&self) -> &str;

    fn tools(&self) -> Vec<Box<dyn Tool>> {
        vec![]
    }

    fn on_load(&self) -> Result<()> {
        Ok(())
    }

    fn on_unload(&self) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub path: String,
}

pub struct PluginManager {
    plugins: HashMap<String, Arc<dyn Plugin>>,
    tool_registry: Option<ToolRegistry>,
    plugin_dirs: Vec<PathBuf>,
}

impl PluginManager {
    pub fn new() -> Self {
        let mut dirs = Vec::new();

        if let Some(config_dir) = dirs::config_dir() {
            dirs.push(config_dir.join("claude-rs").join("plugins"));
        }
        dirs.push(PathBuf::from(".claude-rs/plugins"));

        Self {
            plugins: HashMap::new(),
            tool_registry: None,
            plugin_dirs: dirs,
        }
    }

    pub fn with_registry(mut self, registry: ToolRegistry) -> Self {
        self.tool_registry = Some(registry);
        self
    }

    pub fn with_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.plugin_dirs.extend(dirs);
        self
    }

    /// Load all plugins from configured directories
    pub fn load_all(&mut self) -> Result<Vec<PluginInfo>> {
        let mut loaded = Vec::new();
        let plugin_dirs: Vec<_> = self.plugin_dirs.clone();

        for dir in plugin_dirs {
            if dir.exists() && dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().map_or(false, |e| e == "toml") {
                            if let Some(info) = self.load_plugin(&path)? {
                                loaded.push(info);
                            }
                        }
                    }
                }
            }
        }

        Ok(loaded)
    }

    /// Load a single plugin from a config file
    fn load_plugin(&mut self, config_path: &PathBuf) -> Result<Option<PluginInfo>> {
        let content = std::fs::read_to_string(config_path)?;
        let config: PluginConfig = toml::from_str(&content)?;

        let plugin: Arc<dyn Plugin> = match config.plugin_type.as_str() {
            "builtin" => match self.load_builtin_plugin(&config.name) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Failed to load builtin plugin '{}': {}", config.name, e);
                    return Ok(None);
                }
            },
            _ => return Ok(None),
        };

        plugin.on_load()?;

        if let Some(registry) = &mut self.tool_registry {
            for tool in plugin.tools() {
                let _ = registry.register_boxed(tool);
            }
        }

        let info = PluginInfo {
            name: plugin.name().to_string(),
            version: plugin.version().to_string(),
            description: plugin.description().to_string(),
            path: config_path.to_string_lossy().to_string(),
        };

        self.plugins.insert(info.name.clone(), plugin);

        Ok(Some(info))
    }

    /// Load built-in plugin by name
    fn load_builtin_plugin(&self, name: &str) -> Result<Arc<dyn Plugin>> {
        match name {
            "example" => Ok(Arc::new(ExamplePlugin) as Arc<dyn Plugin>),
            _ => anyhow::bail!("Unknown builtin plugin: {}", name),
        }
    }

    /// Get loaded plugin by name
    pub fn get(&self, name: &str) -> Option<Arc<dyn Plugin>> {
        self.plugins.get(name).cloned()
    }

    /// List all loaded plugins
    pub fn list(&self) -> Vec<PluginInfo> {
        self.plugins
            .iter()
            .map(|(name, plugin)| PluginInfo {
                name: name.clone(),
                version: plugin.version().to_string(),
                description: plugin.description().to_string(),
                path: String::new(),
            })
            .collect()
    }

    /// Unload a plugin
    pub fn unload(&mut self, name: &str) -> Result<()> {
        if let Some(plugin) = self.plugins.remove(name) {
            plugin.on_unload()?;
        }
        Ok(())
    }
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct PluginConfig {
    name: String,
    plugin_type: String,
    version: Option<String>,
}

struct ExamplePlugin;

impl Plugin for ExamplePlugin {
    fn name(&self) -> &str {
        "example"
    }

    fn version(&self) -> &str {
        "0.1.0"
    }

    fn description(&self) -> &str {
        "Example plugin"
    }
}
