//! ARITY-style path-based permission system
//!
//! Learning from OpenCode src/permission/arity.ts
//! Allows fine-grained control over tool access based on file paths

use std::collections::HashMap;
use std::path::Path;

/// Permission decision at three levels
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArityRule {
    Allow,
    Ask,
    Deny,
}

impl ArityRule {
    /// Merge two rules (Deny > Ask > Allow)
    pub fn merge(&self, other: Self) -> Self {
        match (self, other) {
            (ArityRule::Deny, _) | (_, ArityRule::Deny) => ArityRule::Deny,
            (ArityRule::Ask, _) | (_, ArityRule::Ask) => ArityRule::Ask,
            (ArityRule::Allow, ArityRule::Allow) => ArityRule::Allow,
        }
    }
}

/// Path pattern for matching (supports glob-style patterns)
#[derive(Debug, Clone)]
pub struct PathPattern {
    pattern: String,
    is_wildcard: bool,
    extensions: Vec<String>,
}

impl PathPattern {
    pub fn new(pattern: impl Into<String>) -> Self {
        let pattern = pattern.into();
        let mut is_wildcard = false;
        let mut extensions = Vec::new();

        if pattern == "*" {
            is_wildcard = true;
        } else if pattern.contains('*') {
            if pattern.starts_with("*.") {
                // Extension pattern like "*.env"
                is_wildcard = true;
                extensions.push(pattern[2..].to_string());
            }
        }

        Self {
            pattern,
            is_wildcard,
            extensions,
        }
    }

    /// Check if a path matches this pattern
    pub fn matches(&self, path: &Path) -> bool {
        if self.pattern == "*" {
            return true;
        }

        let path_str = path.to_string_lossy();

        // Exact match
        if path_str == self.pattern {
            return true;
        }

        // Extension match
        if let Some(ext) = path.extension() {
            if let Some(ext_str) = ext.to_str() {
                if self.extensions.contains(&ext_str.to_lowercase()) {
                    return true;
                }
            }
        }

        // Glob match (simplified - full glob matching would require glob crate)
        if self.is_wildcard {
            if self.pattern.ends_with('*') {
                let prefix = &self.pattern[..self.pattern.len() - 1];
                return path_str.starts_with(prefix);
            }
        }

        false
    }
}

/// ARITY permission table
#[derive(Clone)]
pub struct ArityTable {
    /// Tool name -> (Path pattern -> Rule)
    tool_rules: HashMap<String, Vec<(PathPattern, ArityRule)>>,
    /// Global path rules applicable to all tools
    global_path_rules: Vec<(PathPattern, ArityRule)>,
}

impl ArityTable {
    pub fn new() -> Self {
        Self {
            tool_rules: HashMap::new(),
            global_path_rules: Vec::new(),
        }
    }

    /// Add a rule for a specific tool
    pub fn add_tool_rule(&mut self, tool: &str, path_pattern: impl AsRef<str>, rule: ArityRule) {
        let pattern = PathPattern::new(path_pattern.as_ref());
        self.tool_rules
            .entry(tool.to_string())
            .or_insert_with(Vec::new)
            .push((pattern, rule));
    }

    /// Add a global path rule (applies to all tools)
    pub fn add_global_path_rule(&mut self, path_pattern: impl AsRef<str>, rule: ArityRule) {
        let pattern = PathPattern::new(path_pattern.as_ref());
        self.global_path_rules.push((pattern, rule));
    }

    /// Check permission for a tool against a path
    pub fn check(&self, tool: &str, path: Option<&Path>) -> ArityRule {
        let mut final_rule = ArityRule::Allow; // Default: Allow

        // Check global path rules first
        if let Some(path) = path {
            for (pattern, rule) in &self.global_path_rules {
                if pattern.matches(path) {
                    final_rule = final_rule.merge(*rule);
                }
            }
        }

        // Check tool-specific rules
        if let Some(rules) = self.tool_rules.get(tool) {
            for (pattern, rule) in rules {
                match path {
                    Some(p) if pattern.matches(p) => {
                        final_rule = final_rule.merge(*rule);
                    }
                    None if pattern.pattern == "*" => {
                        final_rule = final_rule.merge(*rule);
                    }
                    _ => {}
                }
            }
        }

        final_rule
    }

    /// Merge two tables (later table overrides on conflicts)
    pub fn merge(&self, other: &Self) -> Self {
        let mut merged = Self::new();

        // Copy this table's rules
        for (tool, rules) in &self.tool_rules {
            for (pattern, rule) in rules {
                merged
                    .tool_rules
                    .entry(tool.clone())
                    .or_insert_with(Vec::new)
                    .push((pattern.clone(), *rule));
            }
        }

        for (pattern, rule) in &self.global_path_rules {
            merged.global_path_rules.push((pattern.clone(), *rule));
        }

        // Merge in other table's rules (overriding)
        for (tool, rules) in &other.tool_rules {
            for (pattern, rule) in rules {
                merged
                    .tool_rules
                    .entry(tool.clone())
                    .or_insert_with(Vec::new)
                    .push((pattern.clone(), *rule));
            }
        }

        for (pattern, rule) in &other.global_path_rules {
            merged.global_path_rules.push((pattern.clone(), *rule));
        }

        merged
    }
}

impl Default for ArityTable {
    fn default() -> Self {
        Self::new()
    }
}

/// Default permission rules (from OpenCode defaults)
pub fn default_permissions() -> ArityTable {
    let mut table = ArityTable::new();

    // Global path rules (from OpenCode agent.ts defaults)
    table.add_global_path_rule("*", ArityRule::Allow);
    table.add_global_path_rule("*.env", ArityRule::Ask);
    table.add_global_path_rule("*.env.*", ArityRule::Ask);
    table.add_global_path_rule(".opencode", ArityRule::Allow); // AI's own files

    // Tool-specific rules
    table.add_tool_rule("bash", "sudo", ArityRule::Ask);
    table.add_tool_rule("bash", "rm -rf", ArityRule::Ask);

    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_pattern_wildcard() {
        let pattern = PathPattern::new("*");
        assert!(pattern.matches(Path::new("any/file.txt")));
        assert!(pattern.matches(Path::new("test.env")));
    }

    #[test]
    fn test_path_pattern_extension() {
        let pattern = PathPattern::new("*.env");
        assert!(pattern.matches(Path::new(".env")));
        assert!(pattern.matches(Path::new("prod.env")));
        assert!(!pattern.matches(Path::new("config.txt")));
    }

    #[test]
    fn test_arity_merge() {
        assert_eq!(ArityRule::Allow.merge(ArityRule::Allow), ArityRule::Allow);
        assert_eq!(ArityRule::Allow.merge(ArityRule::Ask), ArityRule::Ask);
        assert_eq!(ArityRule::Ask.merge(ArityRule::Deny), ArityRule::Deny);
        assert_eq!(ArityRule::Deny.merge(ArityRule::Allow), ArityRule::Deny);
    }

    #[test]
    fn test_arity_table() {
        let mut table = ArityTable::new();
        table.add_tool_rule("bash", "*.sh", ArityRule::Allow);
        table.add_global_path_rule(".git", ArityRule::Deny);

        assert_eq!(
            table.check("bash", Some(Path::new("test.sh"))),
            ArityRule::Allow
        );
        assert_eq!(
            table.check("bash", Some(Path::new(".git/config"))),
            ArityRule::Deny
        );
    }
}
