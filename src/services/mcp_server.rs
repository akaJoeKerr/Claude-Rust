//! MCP (Model Context Protocol) Server Implementation
//!
//! This module provides a full-featured MCP server for handling
//! client connections, resource management, and tool execution.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

pub mod server_traits {
    use anyhow::Result;
    use serde_json::Value;
    
    use super::{Resource, Tool};

    pub trait ResourceProvider: Send + Sync {
        fn list_resources(&self) -> Result<Vec<Resource>>;
        fn read_resource(&self, uri: &str) -> Result<Value>;
    }

    pub trait ToolProvider: Send + Sync {
        fn list_tools(&self) -> Result<Vec<Tool>>;
        fn call_tool(&self, name: &str, arguments: Value) -> Result<Value>;
    }
}

use server_traits::{ResourceProvider, ToolProvider};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServerCapabilities {
    #[serde(default)]
    pub resources: ResourceServerCapabilities,
    #[serde(default)]
    pub tools: ToolServerCapabilities,
    #[serde(default)]
    pub prompts: PromptServerCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResourceServerCapabilities {
    #[serde(default)]
    pub subscribe: bool,
    #[serde(default)]
    pub list_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolServerCapabilities {
    #[serde(default)]
    pub list_changed: bool,
    #[serde(default)]
    pub call: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PromptServerCapabilities {
    #[serde(default)]
    pub list_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

pub const JSONRPC_VERSION: &str = "2.0";
pub const ERR_PARSE_ERROR: i32 = -32700;
pub const ERR_INVALID_REQUEST: i32 = -32600;
pub const ERR_METHOD_NOT_FOUND: i32 = -32601;
pub const ERR_INVALID_PARAMS: i32 = -32602;
pub const ERR_INTERNAL_ERROR: i32 = -32603;

pub struct McpServer {
    info: ServerInfo,
    capabilities: ServerCapabilities,
    resource_provider: Option<Arc<dyn ResourceProvider>>,
    tool_provider: Option<Arc<dyn ToolProvider>>,
    initialized: Arc<RwLock<bool>>,
}

impl McpServer {
    pub fn new(name: &str, version: &str) -> Self {
        Self {
            info: ServerInfo {
                name: name.to_string(),
                version: version.to_string(),
            },
            capabilities: ServerCapabilities::default(),
            resource_provider: None,
            tool_provider: None,
            initialized: Arc::new(RwLock::new(false)),
        }
    }

    pub fn with_resources(mut self, provider: Arc<dyn ResourceProvider>) -> Self {
        self.capabilities.resources = ResourceServerCapabilities {
            subscribe: true,
            list_changed: true,
        };
        self.resource_provider = Some(provider);
        self
    }

    pub fn with_tools(mut self, provider: Arc<dyn ToolProvider>) -> Self {
        self.capabilities.tools = ToolServerCapabilities {
            list_changed: true,
            call: true,
        };
        self.tool_provider = Some(provider);
        self
    }

    pub fn with_prompts(mut self) -> Self {
        self.capabilities.prompts = PromptServerCapabilities {
            list_changed: true,
        };
        self
    }

    pub async fn handle_request(&self, request: JsonRpcRequest) -> JsonRpcResponse {
        let request_id = request.id.clone();

        let result = match request.method.as_str() {
            "initialize" => self.handle_initialize(request.params).await,
            "resources/list" => self.handle_resources_list(request.params).await,
            "resources/read" => self.handle_resources_read(request.params).await,
            "tools/list" => self.handle_tools_list(request.params).await,
            "tools/call" => self.handle_tools_call(request.params).await,
            "prompts/list" => self.handle_prompts_list(request.params).await,
            "ping" => self.handle_ping(request.params).await,
            _ => Err(anyhow::anyhow!("Method not found: {}", request.method)),
        };

        match result {
            Ok(value) => JsonRpcResponse {
                jsonrpc: JSONRPC_VERSION.to_string(),
                id: request_id,
                result: Some(value),
                error: None,
            },
            Err(e) => JsonRpcResponse {
                jsonrpc: JSONRPC_VERSION.to_string(),
                id: request_id,
                result: None,
                error: Some(JsonRpcError {
                    code: ERR_INTERNAL_ERROR,
                    message: e.to_string(),
                    data: None,
                }),
            },
        }
    }

    async fn handle_initialize(&self, params: Option<Value>) -> Result<Value> {
        let client_info = params
            .as_ref()
            .and_then(|p| p.get("clientInfo"))
            .and_then(|v| {
                let val = v.clone();
                serde_json::from_value::<ClientInfo>(val).ok()
            });

        if let Some(info) = client_info {
            tracing::info!("Client initialized: {} v{}", info.name, info.version);
        }

        *self.initialized.write().await = true;

        Ok(serde_json::json!({
            "protocolVersion": "2024-11-05",
            "capabilities": self.capabilities,
            "serverInfo": self.info
        }))
    }

    async fn handle_resources_list(&self, _params: Option<Value>) -> Result<Value> {
        if !*self.initialized.read().await {
            anyhow::bail!("Server not initialized");
        }

        let resources = match &self.resource_provider {
            Some(provider) => provider.list_resources()?,
            None => vec![],
        };

        Ok(serde_json::json!({ "resources": resources }))
    }

    async fn handle_resources_read(&self, params: Option<Value>) -> Result<Value> {
        if !*self.initialized.read().await {
            anyhow::bail!("Server not initialized");
        }

        let uri = params
            .as_ref()
            .and_then(|p| p.get("uri"))
            .and_then(|v| v.as_str())
            .context("Missing uri parameter")?;

        let content = match &self.resource_provider {
            Some(provider) => provider.read_resource(uri)?,
            None => serde_json::json!({ "error": "No resource provider" }),
        };

        Ok(serde_json::json!({
            "contents": [{
                "uri": uri,
                "mimeType": "text/plain",
                "text": content
            }]
        }))
    }

    async fn handle_tools_list(&self, _params: Option<Value>) -> Result<Value> {
        if !*self.initialized.read().await {
            anyhow::bail!("Server not initialized");
        }

        let tools = match &self.tool_provider {
            Some(provider) => provider.list_tools()?,
            None => vec![],
        };

        Ok(serde_json::json!({ "tools": tools }))
    }

    async fn handle_tools_call(&self, params: Option<Value>) -> Result<Value> {
        if !*self.initialized.read().await {
            anyhow::bail!("Server not initialized");
        }

        let name = params
            .as_ref()
            .and_then(|p| p.get("name"))
            .and_then(|v| v.as_str())
            .context("Missing name parameter")?;

        let arguments = params
            .as_ref()
            .and_then(|p| p.get("arguments"))
            .cloned()
            .unwrap_or(Value::Object(serde_json::Map::new()));

        let result = match &self.tool_provider {
            Some(provider) => provider.call_tool(name, arguments)?,
            None => serde_json::json!({ "error": "No tool provider" }),
        };

        Ok(serde_json::json!({
            "content": [{
                "type": "text",
                "text": result.to_string()
            }]
        }))
    }

    async fn handle_prompts_list(&self, _params: Option<Value>) -> Result<Value> {
        if !*self.initialized.read().await {
            anyhow::bail!("Server not initialized");
        }

        Ok(serde_json::json!({ "prompts": [] }))
    }

    async fn handle_ping(&self, _params: Option<Value>) -> Result<Value> {
        Ok(serde_json::json!({ "pong": true }))
    }

    pub fn is_initialized(&self) -> Arc<RwLock<bool>> {
        self.initialized.clone()
    }

    pub fn server_info(&self) -> &ServerInfo {
        &self.info
    }

    pub fn capabilities(&self) -> &ServerCapabilities {
        &self.capabilities
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub uri: String,
    pub name: String,
    pub description: Option<String>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_server_creation() {
        let server = McpServer::new("test-server", "1.0.0");
        assert_eq!(server.server_info().name, "test-server");
        assert_eq!(server.server_info().version, "1.0.0");
    }

    #[tokio::test]
    async fn test_initialize() {
        let server = McpServer::new("test", "1.0.0");
        
        let request = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Value::Number(1.into()),
            method: "initialize".to_string(),
            params: Some(serde_json::json!({
                "clientInfo": { "name": "test-client", "version": "1.0.0" }
            })),
        };

        let response = server.handle_request(request).await;
        assert!(response.result.is_some());
    }
}