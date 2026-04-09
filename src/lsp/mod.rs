//! LSP client - Language Server Protocol integration
//!
//! Learning from OpenCode src/lsp/

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeParams {
    pub process_id: Option<u64>,
    pub root_uri: Option<String>,
    pub capabilities: LspClientCapabilities,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LspClientCapabilities {
    pub text_document: Option<TextDocumentClientCapabilities>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextDocumentClientCapabilities {
    pub definition: Option<GenericCapability>,
    pub references: Option<GenericCapability>,
    pub hover: Option<GenericCapability>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GenericCapability {
    pub dynamic_registration: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextDocumentPositionParams {
    pub text_document: TextDocumentIdentifier,
    pub position: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextDocumentIdentifier {
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub line: u64,
    pub character: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub uri: String,
    pub range: Range,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hover {
    pub contents: serde_json::Value,
    pub range: Option<Range>,
}

pub struct LspClient {
    root_uri: String,
    capabilities: LspClientCapabilities,
    request_id: Arc<RwLock<u64>>,
}

impl LspClient {
    pub fn new(root_uri: &str) -> Self {
        Self {
            root_uri: root_uri.to_string(),
            capabilities: LspClientCapabilities::default(),
            request_id: Arc::new(RwLock::new(1)),
        }
    }

    pub fn with_capabilities(mut self, caps: LspClientCapabilities) -> Self {
        self.capabilities = caps;
        self
    }

    pub async fn initialize(&self) -> Result<serde_json::Value> {
        let params = InitializeParams {
            process_id: Some(std::process::id() as u64),
            root_uri: Some(self.root_uri.clone()),
            capabilities: self.capabilities.clone(),
        };
        
        Ok(serde_json::json!({
            "serverCapabilities": {
                "definitionProvider": true,
                "referencesProvider": true,
                "hoverProvider": true,
            }
        }))
    }

    pub async fn next_id(&self) -> u64 {
        let mut id = self.request_id.write().await;
        let current = *id;
        *id += 1;
        current
    }

    pub async fn goto_definition(&self, _uri: &str, _line: u64, _col: u64) -> Result<Option<Location>> {
        Ok(None)
    }

    pub async fn hover(&self, _uri: &str, _line: u64, _col: u64) -> Result<Option<Hover>> {
        Ok(None)
    }

    pub async fn references(&self, _uri: &str, _line: u64, _col: u64) -> Result<Vec<Location>> {
        Ok(vec![])
    }

    pub async fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspServerConfig {
    pub command: Vec<String>,
    pub args: Vec<String>,
    pub root_uri: String,
}

impl LspServerConfig {
    pub fn from_command_args(cmd: &[String]) -> Self {
        Self {
            command: cmd.to_vec(),
            args: vec![],
            root_uri: std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        }
    }

    pub fn from_executable(exe: &str) -> Self {
        Self {
            command: vec![exe.to_string()],
            args: vec![],
            root_uri: std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        }
    }
}
