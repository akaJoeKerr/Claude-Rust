//! Command system registry and management
//!
//! This module provides the command registry for registering, discovering,
//! and executing commands in the claude-rs command system.

pub mod init;
pub mod version;
pub mod commit;
pub mod review;
pub mod brief;
pub mod advisor;
pub mod file;
pub mod status;
pub mod config;
pub mod diff;
pub mod help;
pub mod skills;
pub mod branch;
pub mod clear;
pub mod doctor;
pub mod tasks;

use std::collections::HashMap;
use std::sync::Arc;
use crate::command::{Command, CommandContext, CommandResult, CommandError};

/// Command Registry
///
/// Central registry for all commands, providing registration,
/// discovery, and execution capabilities.
pub struct CommandRegistry {
    /// Map of command name to command instance
    commands: HashMap<String, Arc<dyn Command>>,
    
    /// Map of command aliases to canonical command names
    aliases: HashMap<String, String>,
}

impl CommandRegistry {
    /// Create a new empty command registry
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
            aliases: HashMap::new(),
        }
    }
    
    /// Register a command
    ///
    /// Returns false if a command with the same name is already registered.
    pub fn register(&mut self, command: Arc<dyn Command>) -> bool {
        let name = command.name().to_lowercase();
        
        if self.commands.contains_key(&name) {
            return false;
        }
        
        self.commands.insert(name, command);
        true
    }
    
    /// Register a command with aliases
    ///
    /// Returns false if a command with the same name is already registered.
    pub fn register_with_aliases(
        &mut self,
        command: Arc<dyn Command>,
        aliases: Vec<String>,
    ) -> bool {
        if !self.register(command) {
            return false;
        }
        
        let command_name = self.commands.keys().last().unwrap().clone();
        
        for alias in aliases {
            self.aliases.insert(alias.to_lowercase(), command_name.clone());
        }
        
        true
    }
    
    /// Unregister a command by name
    pub fn unregister(&mut self, name: &str) -> Option<Arc<dyn Command>> {
        let name_lower = name.to_lowercase();
        self.commands.remove(&name_lower)
    }
    
    /// Check if a command is registered
    pub fn contains(&self, name: &str) -> bool {
        let name_lower = name.to_lowercase();
        self.commands.contains_key(&name_lower) || self.aliases.contains_key(&name_lower)
    }
    
    /// Get a command by name (including aliases)
    pub fn get(&self, name: &str) -> Option<Arc<dyn Command>> {
        let name_lower = name.to_lowercase();
        
        // First check direct commands
        if let Some(cmd) = self.commands.get(&name_lower) {
            return Some(Arc::clone(cmd));
        }
        
        // Then check aliases
        if let Some(canonical_name) = self.aliases.get(&name_lower) {
            return self.commands.get(canonical_name).map(Arc::clone);
        }
        
        None
    }
    
    /// Execute a command by name with the given context
    pub async fn execute(
        &self,
        name: &str,
        ctx: &CommandContext,
    ) -> Result<CommandResult, CommandError> {
        let command = self.get(name)
            .ok_or_else(|| CommandError::ExecutionFailed(format!(
                "Command '{}' not found",
                name
            )))?;
        
        command.execute(ctx).await
    }
    
    /// List all registered command names
    pub fn list(&self) -> Vec<String> {
        let mut names: Vec<String> = self.commands.keys().cloned().collect();
        names.sort();
        names
    }
    
    /// List all registered commands with their descriptions
    pub fn list_with_descriptions(&self) -> Vec<(String, String)> {
        let mut items: Vec<(String, String)> = self.commands
            .iter()
            .map(|(name, cmd)| (name.clone(), cmd.description().to_string()))
            .collect();
        
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }
    
    /// Get help text for a command
    pub fn help(&self, name: &str) -> Option<String> {
        let command = self.get(name)?;
        
        let help = command.help().unwrap_or(command.description());
        let examples = command.examples();
        
        let mut output = format!("{}\n", help);
        
        if !examples.is_empty() {
            output.push_str("\nExamples:\n");
            for example in examples {
                output.push_str(&format!("  {}\n", example));
            }
        }
        
        Some(output)
    }
    
    /// Get the command categories
    pub fn categories(&self) -> Vec<String> {
        use std::collections::HashSet;
        
        let mut categories: HashSet<String> = self.commands
            .values()
            .map(|cmd| cmd.category().display_name().to_string())
            .collect();
        
        let mut sorted: Vec<String> = categories.into_iter().collect();
        sorted.sort();
        sorted
    }
    
    /// List commands filtered by category
    pub fn list_by_category(&self, category_name: &str) -> Vec<String> {
        self.commands
            .iter()
            .filter(|(_, cmd)| {
                cmd.category().display_name() == category_name
                    || cmd.category().display_name().to_lowercase() == category_name.to_lowercase()
            })
            .map(|(name, _)| name.clone())
            .collect()
    }
    
    /// Get command count
    pub fn count(&self) -> usize {
        self.commands.len()
    }
    
    /// Get alias count
    pub fn alias_count(&self) -> usize {
        self.aliases.len()
    }
    
    /// Validate command name
    pub fn validate_name(name: &str) -> Result<(), CommandError> {
        if name.is_empty() {
            return Err(CommandError::Validation("Command name cannot be empty".to_string()));
        }
        
        if name.trim() != name {
            return Err(CommandError::Validation("Command name cannot start or end with whitespace".to_string()));
        }
        
        if name.len() > 50 {
            return Err(CommandError::Validation("Command name too long (max 50 characters)".to_string()));
        }
        
        // Check for invalid characters
        if !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return Err(CommandError::Validation(
                "Command name can only contain alphanumeric characters, hyphens, and underscores".to_string()
            ));
        }
        
        Ok(())
    }
    
    /// Search for commands by description
    pub fn search(&self, query: &str) -> Vec<String> {
        let query_lower = query.to_lowercase();
        
        self.commands
            .iter()
            .filter(|(name, cmd)| {
                name.contains(&query_lower)
                    || cmd.description().to_lowercase().contains(&query_lower)
            })
            .map(|(name, _)| name.clone())
            .collect()
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Command builder for easy command registration
pub struct CommandBuilder {
    registry: CommandRegistry,
}

impl CommandBuilder {
    /// Create a new command builder
    pub fn new() -> Self {
        Self {
            registry: CommandRegistry::new(),
        }
    }
    
    /// Register a command
    pub fn register(mut self, command: Arc<dyn Command>) -> Self {
        self.registry.register(command);
        self
    }
    
    /// Register a command with aliases
    pub fn register_with_aliases(mut self, command: Arc<dyn Command>, aliases: Vec<String>) -> Self {
        self.registry.register_with_aliases(command, aliases);
        self
    }
    
    /// Build the registry
    pub fn build(self) -> CommandRegistry {
        self.registry
    }
}

impl Default for CommandBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::CommandCategory;
    
    // Mock command for testing
    struct MockCommand {
        name: &'static str,
        description: &'static str,
    }
    
    #[async_trait::async_trait]
    impl Command for MockCommand {
        fn name(&self) -> &'static str {
            self.name
        }
        
        fn description(&self) -> &'static str {
            self.description
        }
        
        fn category(&self) -> CommandCategory {
            CommandCategory::General
        }
        
        async fn execute(&self, _ctx: &CommandContext) -> Result<CommandResult, CommandError> {
            Ok(CommandResult::success("Mock executed"))
        }
        
        fn examples(&self) -> Vec<&'static str> {
            vec!["example usage"]
        }
    }
    
    #[test]
    fn test_registry_register() {
        let mut registry = CommandRegistry::new();
        let command = Arc::new(MockCommand {
            name: "test",
            description: "Test command",
        });
        
        assert!(registry.register(Arc::clone(&command)));
        assert!(!registry.register(Arc::clone(&command))); // Duplicate
        assert_eq!(registry.count(), 1);
    }
    
    #[test]
    fn test_registry_get() {
        let mut registry = CommandRegistry::new();
        let command = Arc::new(MockCommand {
            name: "test",
            description: "Test command",
        });
        
        registry.register(Arc::clone(&command));
        
        assert!(registry.get("test").is_some());
        assert!(registry.get("TEST").is_some()); // Case insensitive
        assert!(registry.get("nonexistent").is_none());
    }
    
    #[test]
    fn test_registry_aliases() {
        let mut registry = CommandRegistry::new();
        let command = Arc::new(MockCommand {
            name: "commit",
            description: "Commit changes",
        });
        
        registry.register_with_aliases(Arc::clone(&command), vec!["cm".to_string()]);
        
        assert!(registry.get("commit").is_some());
        assert!(registry.get("cm").is_some());
        assert_eq!(registry.alias_count(), 1);
    }
    
    #[test]
    fn test_registry_list() {
        let mut registry = CommandRegistry::new();
        
        registry.register(Arc::new(MockCommand {
            name: "test1",
            description: "Test 1",
        }));
        
        registry.register(Arc::new(MockCommand {
            name: "test2",
            description: "Test 2",
        }));
        
        let commands = registry.list();
        assert_eq!(commands.len(), 2);
        assert!(commands.contains(&"test1".to_string()));
        assert!(commands.contains(&"test2".to_string()));
    }
    
    #[test]
    fn test_registry_validate_name() {
        assert!(CommandRegistry::validate_name("test").is_ok());
        assert!(CommandRegistry::validate_name("test-command").is_ok());
        
        assert!(CommandRegistry::validate_name("").is_err());
        assert!(CommandRegistry::validate_name(" test").is_err());
        assert!(CommandRegistry::validate_name("test ").is_err());
        assert!(CommandRegistry::validate_name("test command").is_err());
        assert!(CommandRegistry::validate_name("a".repeat(51).as_str()).is_err());
    }
    
    #[test]
    fn test_registry_search() {
        let mut registry = CommandRegistry::new();
        
        registry.register(Arc::new(MockCommand {
            name: "commit",
            description: "Commit changes to git",
        }));
        
        registry.register(Arc::new(MockCommand {
            name: "status",
            description: "Show git status",
        }));
        
        let results = registry.search("git");
        assert_eq!(results.len(), 2);
        
        let results = registry.search("commit");
        assert_eq!(results.len(), 1);
        assert!(results.contains(&"commit".to_string()));
    }
    
    #[tokio::test]
    async fn test_registry_execute() {
        let mut registry = CommandRegistry::new();
        let command = Arc::new(MockCommand {
            name: "test",
            description: "Test command",
        });
        
        registry.register(Arc::clone(&command));
        
        let ctx = CommandContext {
            workspace: std::path::PathBuf::from("."),
            git_repo_path: None,
            config: Arc::new(Default::default()),
            verbose: false,
            dry_run: false,
            auto_confirm: false,
        };

        
        let result = registry.execute("test", &ctx).await;
        assert!(result.is_ok());
        assert!(result.unwrap().is_success());
    }
}
