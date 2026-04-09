//! API Service - abstraction over different AI providers
//!
//! Extracted from Claude Code services/api/ and inspired by OpenCode provider system

use async_trait::async_trait;
use anyhow::{Context, Result};
use futures_util::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::debug;

use super::ServiceFactory;

/// Message for API requests
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMessage {
    pub role: String,
    pub content: Option<serde_json::Value>,
    pub tool_calls: Option<Vec<ToolCall>>,
}

impl ApiMessage {
    pub fn text(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: Some(serde_json::json!(content.into())),
            tool_calls: None,
        }
    }

    pub fn with_content(role: impl Into<String>, content: serde_json::Value) -> Self {
        Self {
            role: role.into(),
            content: Some(content),
            tool_calls: None,
        }
    }

    pub fn with_tool_calls(role: impl Into<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: role.into(),
            content: None,
            tool_calls: Some(tool_calls),
        }
    }

    pub fn to_openai_message(&self) -> serde_json::Value {
        if let Some(ref tool_calls) = self.tool_calls {
            json!({
                "role": self.role,
                "tool_calls": tool_calls
            })
        } else if let Some(ref content) = self.content {
            json!({
                "role": self.role,
                "content": content
            })
        } else {
            json!({
                "role": self.role,
                "content": ""
            })
        }
    }
}

/// API response
#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub id: String,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<ApiUsage>,
    pub finish_reason: Option<String>,
    pub model: Option<String>,
}

/// Streaming chunk from API
#[derive(Debug, Clone)]
pub struct StreamChunk {
    pub delta: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
}

/// Tool call in response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: String,
    pub function: ToolFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: String,
}

impl ToolCall {
    pub fn new(id: impl Into<String>, name: impl Into<String>, arguments: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            call_type: "function".to_string(),
            function: ToolFunction {
                name: name.into(),
                arguments: arguments.into(),
            }
        }
    }
}

/// API usage statistics
#[derive(Debug, Clone)]
pub struct ApiUsage {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
}

/// Simple iterator-based stream for SSE chunks
struct ChunkStream {
    chunks: std::vec::IntoIter<Result<StreamChunk>>,
}

impl ChunkStream {
    fn new(chunks: Vec<StreamChunk>) -> Self {
        Self { chunks: chunks.into_iter().map(Ok).collect::<Vec<_>>().into_iter() }
    }
}

impl Stream for ChunkStream {
    type Item = Result<StreamChunk>;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let this = self.get_mut();
        std::task::Poll::Ready(this.chunks.next())
    }
}

/// Abstract API service (learning from OpenCode Provider trait)
#[async_trait]
pub trait ApiService: Send + Sync {
    /// Send messages and get response
    async fn send_message(&self, messages: Vec<ApiMessage>) -> Result<ApiResponse>;

    /// Send messages and get streaming response
    async fn send_message_stream(
        &self,
        messages: Vec<ApiMessage>
    ) -> Result<Box<dyn Stream<Item = Result<StreamChunk>> + Send + Unpin>>;

    /// Estimate tokens for messages
    fn estimate_tokens(&self, messages: &[ApiMessage]) -> usize;

    /// Get model name
    fn model_name(&self) -> &str;

    /// Check if streaming is supported
    fn supports_streaming(&self) -> bool;
}

/// Anthropic-compatible API client service
pub struct AnthropicApiService {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
    max_tokens: u32,
    supports_stream: bool,
}

impl AnthropicApiService {
    pub fn new(api_key: String, base_url: String, model: String, max_tokens: u32) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .unwrap();

        Self {
            client,
            api_key,
            base_url,
            model,
            max_tokens,
            supports_stream: false,  // Disable streaming temporarily
        }
    }

    pub fn with_streaming(mut self, enable: bool) -> Self {
        self.supports_stream = enable;
        self
    }

    pub fn from_config(config: &crate::types::Config) -> Result<Self> {
        let api_key = config.api.api_key.as_ref()
            .ok_or_else(|| anyhow::anyhow!("API key not configured"))?
            .clone();

        let base_url = config.api.base_url.as_ref()
            .map(|s| s.clone())
            .unwrap_or_else(|| "https://api.anthropic.com".to_string());

        let model = config.api.model.as_ref()
            .map(|s| s.clone())
            .unwrap_or_else(|| "claude-3-5-sonnet-20241022".to_string());

        let max_tokens = config.api.max_tokens.unwrap_or(8192);

        Ok(Self::new(api_key, base_url, model, max_tokens))
    }

    fn get_endpoint(&self) -> String {
        if self.base_url.ends_with("/v1") {
            format!("{}/chat/completions", self.base_url)
        } else {
            format!("{}/v1/chat/completions", self.base_url)
        }
    }

    fn parse_tool_calls(choices: &[serde_json::Value]) -> Vec<ToolCall> {
        choices.iter()
            .filter_map(|choice| {
                choice["message"]["tool_calls"].as_array()
            })
            .flat_map(|calls| {
                calls.iter().filter_map(|call| {
                    Some(ToolCall::new(
                        call["id"].as_str().unwrap_or(""),
                        call["function"]["name"].as_str().unwrap_or(""),
                        call["function"]["arguments"].as_str().unwrap_or("")
                    ))
                })
            })
            .collect()
    }
}

#[async_trait]
impl ApiService for AnthropicApiService {
    async fn send_message(&self, messages: Vec<ApiMessage>) -> Result<ApiResponse> {
        let openai_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(ApiMessage::to_openai_message)
            .collect();

        let request = json!({
            "model": self.model,
            "max_tokens": self.max_tokens,
            "messages": openai_messages,
            "stream": false,
            "temperature": 0.0
        });

        let endpoint = self.get_endpoint();

        debug!("Sending non-streaming request to: {}", endpoint);

        let response = self.client
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json")
            .json(&request)
            .send()
            .await
            .context("Failed to send API request")?;

        let status = response.status();
        if !status.is_success() {
            let error = response.text().await?;
            anyhow::bail!("API error ({}): {}", status, error);
        }

        let json: serde_json::Value = response.json().await
            .context("Failed to parse API response")?;

        let choices = json["choices"].as_array()
            .ok_or_else(|| anyhow::anyhow!("No choices in response"))?;

        let choice = choices.first()
            .ok_or_else(|| anyhow::anyhow!("Empty choices array"))?;

        let content = choice["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();

        let tool_calls = Self::parse_tool_calls(choices);

        let usage = json["usage"].as_object().map(|u| ApiUsage {
            prompt_tokens: u["prompt_tokens"].as_u64().unwrap_or(0) as usize,
            completion_tokens: u["completion_tokens"].as_u64().unwrap_or(0) as usize,
            total_tokens: u["total_tokens"].as_u64().unwrap_or(0) as usize,
        });

        let finish_reason = choice["finish_reason"]
            .as_str()
            .map(|s| s.to_string());

        Ok(ApiResponse {
            id: json["id"].as_str().unwrap_or("unknown").to_string(),
            content,
            tool_calls,
            usage,
            finish_reason,
            model: Some(self.model.clone()),
        })
    }

    async fn send_message_stream(
        &self,
        messages: Vec<ApiMessage>
    ) -> Result<Box<dyn Stream<Item = Result<StreamChunk>> + Send + Unpin>> {
        if !self.supports_stream {
            anyhow::bail!("Streaming is currently disabled");
        }

        // TODO: Implement proper streaming using reqwest streaming response
        // For now, fall back to non-streaming API
        let response = self.send_message(messages).await?;

        #[allow(clippy::box_default)]
        struct SingleChunkStream {
            chunk: Option<Result<StreamChunk>>,
        }

        impl Stream for SingleChunkStream {
            type Item = Result<StreamChunk>;

            fn poll_next(
                self: std::pin::Pin<&mut Self>,
                _cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Option<Self::Item>> {
                let this = self.get_mut();
                std::task::Poll::Ready(this.chunk.take())
            }
        }

        let chunk = StreamChunk {
            delta: response.content,
            tool_calls: response.tool_calls,
            finish_reason: response.finish_reason,
        };

        let stream = SingleChunkStream { chunk: Some(Ok(chunk)) };

        Ok(Box::new(stream))
    }

    fn estimate_tokens(&self, messages: &[ApiMessage]) -> usize {
        messages.iter()
            .filter_map(|msg| msg.content.as_ref())
            .map(|content| {
                let s = serde_json::to_string(content).unwrap_or_default();
                s.len() / 4
            })
            .sum()
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn supports_streaming(&self) -> bool {
        self.supports_stream
    }
}

/// ServiceFactory implementation for Anthropic service
pub struct AnthropicServiceFactory {
    config: crate::types::Config,
}

impl AnthropicServiceFactory {
    pub fn new(config: crate::types::Config) -> Self {
        Self { config }
    }
}

impl ServiceFactory for AnthropicServiceFactory {
    type ServiceType = Arc<dyn ApiService>;

    fn create(&self) -> Self::ServiceType {
        Arc::new(AnthropicApiService::from_config(&self.config).unwrap())
    }

    fn name(&self) -> &'static str {
        "anthropic"
    }
}
