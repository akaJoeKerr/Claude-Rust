//! MCP (Model Context Protocol) Client Implementation
//!
//! This module provides a full-featured MCP client for connecting to
//! external MCP servers, discovering resources, and executing operations.

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::types::config::Config;

/// MCP client for communicating with MCP servers
pub struct McpClient {
    server_uri: String,
    transport: Arc<RwLock<Transport>>,
    server_capabilities: Arc<RwLock<Option<ServerCapabilities>>>,
    pending_requests: Arc<RwLock<HashMap<RequestId, PendingRequest>>>,
    next_request_id: Arc<RwLock<u64>>,
}

/// Transport layer for MCP communication
#[derive(Clone)]
enum Transport {
    Http { client: reqwest::Client },
    Websocket { uri: String, sender: Option<mpsc::Sender<Value>> },
}

use tokio::sync::mpsc;

/// Server capabilities advertised during initialization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerCapabilities {
    pub resources: Option<ResourceCapabilities>,
    pub tools: Option<ToolCapabilities>,
    pub prompts: Option<PromptCapabilities>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceCapabilities {
    pub subscribe: bool,
    pub list_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCapabilities {
    pub list_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptCapabilities {
    pub list_changed: bool,
}

/// Request ID for JSON-RPC requests
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum RequestId {
    String(String),
    Number(u64),
}

/// Pending request waiting for response
struct PendingRequest {
    request_type: String,
    sent_at: std::time::Instant,
}

/// Resource available on an MCP server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub uri: String,
    pub name: String,
    pub description: Option<String>,
    pub mime_type: Option<String>,
}

/// Content of a resource
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceContent {
    pub uri: String,
    pub mime_type: Option<String>,
    pub text: Option<String>,
    pub blob: Option<String>,
}

/// Tool available on an MCP server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Invocation result of a tool
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub content: Vec<ContentItem>,
    pub is_error: bool,
    pub _meta: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentItem {
    #[serde(rename = "type")]
    pub content_type: String,
    pub text: Option<String>,
    pub data: Option<String>,
    pub _meta: Option<Value>,
}

/// Initialize result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeResult {
    pub protocol_version: String,
    pub capabilities: ServerCapabilities,
    pub server_info: ServerInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

impl McpClient {
    pub fn new(server_uri: String) -> Self {
        let client = reqwest::Client::new();
        let transport = Arc::new(RwLock::new(Transport::Http { client }));

        Self {
            server_uri,
            transport,
            server_capabilities: Arc::new(RwLock::new(None)),
            pending_requests: Arc::new(RwLock::new(HashMap::new())),
            next_request_id: Arc::new(RwLock::new(0)),
        }
    }

    pub fn new_websocket(uri: String) -> Self {
        let transport = Arc::new(RwLock::new(Transport::Websocket { uri: uri.clone(), sender: None }));

        Self {
            server_uri: uri,
            transport,
            server_capabilities: Arc::new(RwLock::new(None)),
            pending_requests: Arc::new(RwLock::new(HashMap::new())),
            next_request_id: Arc::new(RwLock::new(0)),
        }
    }

    pub async fn initialize(&self) -> Result<InitializeResult> {
        tracing::info!("Initializing MCP server: {}", self.server_uri);

        let params = serde_json::json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "resources": {},
                "tools": {}
            },
            "clientInfo": {
                "name": "claude-rs",
                "version": env!("CARGO_PKG_VERSION")
            }
        });

        let result: Value = self.send_request("initialize", Some(params)).await?;
        let init_result: InitializeResult = serde_json::from_value(result)
            .context("Failed to parse initialize response")?;

        *self.server_capabilities.write().await = Some(init_result.capabilities.clone());

        tracing::info!("MCP server initialized: {}", init_result.server_info.name);
        Ok(init_result)
    }

    pub async fn list_resources(&self) -> Result<Vec<Resource>> {
        let result: Value = self.send_request("resources/list", None).await?;
        let resources: Vec<Resource> = serde_json::from_value(result)
            .context("Failed to parse resources list")?;

        Ok(resources)
    }

    pub async fn read_resource(&self, uri: &str) -> Result<ResourceContent> {
        let params = serde_json::json!({
            "uri": uri
        });

        let result: Value = self.send_request("resources/read", Some(params)).await?;
        let content: ResourceContent = serde_json::from_value(result)
            .context("Failed to parse resource content")?;

        Ok(content)
    }

    pub async fn list_tools(&self) -> Result<Vec<Tool>> {
        let result: Value = self.send_request("tools/list", None).await?;
        let tools: Vec<Tool> = serde_json::from_value(result)
            .context("Failed to parse tools list")?;

        Ok(tools)
    }

    pub async fn call_tool(&self, name: &str, arguments: Option<Value>) -> Result<ToolResult> {
        let params = serde_json::json!({
            "name": name,
            "arguments": arguments.unwrap_or(Value::Object(serde_json::Map::new()))
        });

        let result: Value = self.send_request("tools/call", Some(params)).await?;
        let tool_result: ToolResult = serde_json::from_value(result)
            .context("Failed to parse tool result")?;

        Ok(tool_result)
    }

    async fn send_request(&self, method: &str, params: Option<Value>) -> Result<Value> {
        let request_id = {
            let mut id = self.next_request_id.write().await;
            let current = *id;
            *id += 1;
            RequestId::Number(current)
        };

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": method,
            "params": params
        });

        let mut pending = self.pending_requests.write().await;
        pending.insert(request_id.clone(), PendingRequest {
            request_type: method.to_string(),
            sent_at: std::time::Instant::now(),
        });
        drop(pending);

        let response = match &*self.transport.read().await {
            Transport::Http { client } => {
                client
                    .post(&self.server_uri)
                    .header("Content-Type", "application/json")
                    .json(&request)
                    .send()
                    .await
                    .context("Failed to send request")?
                    .json()
                    .await
                    .context("Failed to parse response")?
            }
            Transport::Websocket { uri, sender } => {
                if let Some(sender) = sender {
                    sender.send(request).await?;
                    return Ok(serde_json::json!({ "pending": true }));
                }
                return Err(anyhow::anyhow!("WebSocket not connected"));
            }
        };

        let mut pending = self.pending_requests.write().await;
        pending.remove(&request_id);

        Ok(response)
    }

    pub async fn is_connected(&self) -> bool {
        self.server_capabilities.read().await.is_some()
    }

    pub async fn get_capabilities(&self) -> Option<ServerCapabilities> {
        self.server_capabilities.read().await.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mcp_client_creation() {
        let client = McpClient::new("http://localhost:3000".to_string());
        assert_eq!(client.server_uri, "http://localhost:3000");
        assert!(!client.is_connected().await);
    }

    #[test]
    fn test_request_id_generation() {
        assert_ne!(RequestId::Number(1), RequestId::Number(2));
    }
}