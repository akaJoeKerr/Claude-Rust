//! MCP Resource Tools
//!
//! This module provides tools for interacting with MCP server resources.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::services::mcp_client::{McpClient, Resource, ResourceContent};
use crate::types::{Tool, ToolContext, ToolInput, ToolResult};

/// Tool for listing available MCP resources
pub struct ListMcpResourcesTool {
    server_uri: String,
}

impl ListMcpResourcesTool {
    pub fn new(server_uri: String) -> Self {
        Self { server_uri }
    }
}

#[async_trait]
impl Tool for ListMcpResourcesTool {
    fn name(&self) -> &str {
        "list_mcp_resources"
    }

    fn description(&self) -> &str {
        "List all available resources on the MCP server"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {},
            "required": []
        })
    }

    async fn execute(&self, _ctx: &ToolContext, _input: ToolInput) -> ToolResult {
        let client = McpClient::new(self.server_uri.clone());
        let init_result = match client.initialize().await {
            Ok(r) => r,
            Err(e) => return ToolResult::Error(format!("Failed to initialize: {}", e)),
        };
        let resources = match client.list_resources().await {
            Ok(r) => r,
            Err(e) => return ToolResult::Error(format!("Failed to list resources: {}", e)),
        };

        let mut output = format!(
            "MCP Server: {} (v{})\nProtocol: {}\n\nFound {} resources:\n",
            init_result.server_info.name, init_result.server_info.version, init_result.protocol_version, resources.len()
        );

        for resource in &resources {
            output.push_str(&format!(
                "  • {} ({})\n",
                resource.name, resource.uri
            ));
            if let Some(desc) = &resource.description {
                output.push_str(&format!("      {}\n", desc));
            }
            if let Some(mime) = &resource.mime_type {
                output.push_str(&format!("      MIME: {}\n", mime));
            }
        }

        ToolResult::Success(crate::types::ToolOutput {
            content: output,
            metadata: serde_json::json!({
                "server_info": init_result.server_info,
                "resource_count": resources.len(),
                "resources": resources,
            }),
        })
    }
}

/// Tool for reading a specific MCP resource
pub struct ReadMcpResourceTool {
    server_uri: String,
}

impl ReadMcpResourceTool {
    pub fn new(server_uri: String) -> Self {
        Self { server_uri }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ReadResourceInput {
    uri: String,
}

#[async_trait]
impl Tool for ReadMcpResourceTool {
    fn name(&self) -> &str {
        "read_mcp_resource"
    }

    fn description(&self) -> &str {
        "Read a specific resource from the MCP server by URI"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "uri": {
                    "type": "string",
                    "description": "The URI of the resource to read"
                }
            },
            "required": ["uri"]
        })
    }

    async fn execute(&self, _ctx: &ToolContext, input: ToolInput) -> ToolResult {
        let args: ReadResourceInput = match serde_json::from_value(input.data.clone()) {
            Ok(v) => v,
            Err(_) => return ToolResult::Error("Failed to parse input".to_string()),
        };

        if args.uri.is_empty() {
            return ToolResult::Error("URI is required".to_string());
        }

        let client = McpClient::new(self.server_uri.clone());
        if client.initialize().await.is_err() {
            return ToolResult::Error("Failed to initialize".to_string());
        }

        let content = match client.read_resource(&args.uri).await {
            Ok(r) => r,
            Err(e) => return ToolResult::Error(format!("Failed to read resource: {}", e)),
        };

        let mut output = format!("Resource: {}\n", content.uri);
        if let Some(mime) = &content.mime_type {
            output.push_str(&format!("MIME Type: {}\n", mime));
        }
        output.push_str("\n--- Content ---\n");

        if let Some(text) = &content.text {
            output.push_str(text);
        } else if let Some(blob) = &content.blob {
            output.push_str(&format!("[Binary content, {} bytes]", blob.len()));
        }

        ToolResult::Success(crate::types::ToolOutput {
            content: output,
            metadata: serde_json::json!({
                "uri": content.uri,
                "mime_type": content.mime_type,
                "has_text": content.text.is_some(),
                "has_blob": content.blob.is_some(),
            }),
        })
    }
}

/// Tool for calling MCP tools
pub struct CallMcpToolTool {
    server_uri: String,
}

impl CallMcpToolTool {
    pub fn new(server_uri: String) -> Self {
        Self { server_uri }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CallMcpToolInput {
    name: String,
    #[serde(default)]
    arguments: serde_json::Value,
}

#[async_trait]
impl Tool for CallMcpToolTool {
    fn name(&self) -> &str {
        "call_mcp_tool"
    }

    fn description(&self) -> &str {
        "Call a tool on the MCP server"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The name of the tool to call"
                },
                "arguments": {
                    "type": "object",
                    "description": "Arguments to pass to the tool",
                    "additionalProperties": true
                }
            },
            "required": ["name"]
        })
    }

    async fn execute(&self, _ctx: &ToolContext, input: ToolInput) -> ToolResult {
        let args: CallMcpToolInput = match serde_json::from_value(input.data.clone()) {
            Ok(v) => v,
            Err(_) => return ToolResult::Error("Failed to parse input".to_string()),
        };

        if args.name.is_empty() {
            return ToolResult::Error("Tool name is required".to_string());
        }

        let client = McpClient::new(self.server_uri.clone());
        if client.initialize().await.is_err() {
            return ToolResult::Error("Failed to initialize".to_string());
        }

        let result = match client.call_tool(&args.name, Some(args.arguments)).await {
            Ok(r) => r,
            Err(e) => return ToolResult::Error(format!("Failed to call tool: {}", e)),
        };

        let mut output = format!("Tool: {}\nError: {}\n\n--- Result ---\n", args.name, result.is_error);
        for content_item in &result.content {
            if let Some(text) = &content_item.text {
                output.push_str(text);
            }
            output.push_str("\n");
        }

        ToolResult::Success(crate::types::ToolOutput {
            content: output,
            metadata: serde_json::json!({
                "tool_name": args.name,
                "is_error": result.is_error,
                "content_count": result.content.len(),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_mcp_resources_creation() {
        let tool = ListMcpResourcesTool::new("http://localhost:3000".to_string());
        assert_eq!(tool.name(), "list_mcp_resources");
        assert_eq!(tool.server_uri, "http://localhost:3000");
    }

    #[test]
    fn test_read_mcp_resource_creation() {
        let tool = ReadMcpResourceTool::new("http://localhost:3000".to_string());
        assert_eq!(tool.name(), "read_mcp_resource");
        assert_eq!(tool.server_uri, "http://localhost:3000");
    }

    #[test]
    fn test_call_mcp_tool_creation() {
        let tool = CallMcpToolTool::new("http://localhost:3000".to_string());
        assert_eq!(tool.name(), "call_mcp_tool");
        assert_eq!(tool.server_uri, "http://localhost:3000");
    }
}
