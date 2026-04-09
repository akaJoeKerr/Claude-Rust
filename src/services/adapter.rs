//! Adapter to bridge legacy AnthropicClient with new ApiService trait

use crate::api::AnthropicClient;
use crate::services::api::{ApiMessage, ApiResponse, ApiService, ApiUsage, ToolCall, StreamChunk};

use anyhow::{Context, Result};
use async_trait::async_trait;
use futures_util::{stream, Stream, StreamExt};
use std::pin::Pin;

type StreamBox = Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>;

/// Adapter wrapper for compatibility with the new ApiService trait
pub struct AnthropicApiAdapter {
    client: AnthropicClient,
    model: String,
}

impl AnthropicApiAdapter {
    pub fn from_client(client: AnthropicClient, model: Option<String>) -> Self {
        Self {
            client,
            model: model.unwrap_or_else(|| "claude-3-5-sonnet-20241022".to_string()),
        }
    }
}

#[async_trait]
impl ApiService for AnthropicApiAdapter {
    async fn send_message(&self, messages: Vec<ApiMessage>) -> Result<ApiResponse> {
        // Convert ApiMessage to existing Message type
        let claude_messages: Vec<crate::types::message::Message> = messages
            .into_iter()
            .map(|msg| {
                let content = msg.content
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_default();
                match msg.role.as_str() {
                    "user" => crate::types::message::Message::user(&content),
                    "assistant" => crate::types::message::Message::assistant(&content),
                    _ => crate::types::message::Message::user(&content),
                }
            })
            .collect();

        // Use existing client
        let response = self.client.send_message(claude_messages).await
            .context("Failed to send message via AnthropicClient")?;

        // Tool call conversion
        let tool_calls: Vec<ToolCall> = response.tool_uses()
            .into_iter()
            .map(|(id, name, input)| {
                ToolCall::new(
                    id,
                    name,
                    input.to_string()
                )
            })
            .collect();

        // Convert response
        Ok(ApiResponse {
            id: uuid::Uuid::new_v4().to_string(),
            content: response.text_content().unwrap_or_default(),
            tool_calls,
            usage: response.usage.map(|u| ApiUsage {
                prompt_tokens: u.prompt_tokens,
                completion_tokens: u.completion_tokens,
                total_tokens: u.total_tokens,
            }),
            finish_reason: response.stop_reason.map(|_| "stop".to_string()),
            model: Some(self.model.clone()),
        })
    }

    async fn send_message_stream(
        &self,
        _messages: Vec<ApiMessage>,
    ) -> Result<Box<dyn Stream<Item = Result<StreamChunk>> + Send + Unpin>> {
        // The legacy AnthropicClient doesn't support streaming
        // Return an error indicating this limitation
        Err(anyhow::anyhow!("Streaming not supported by legacy AnthropicClient adapter. Use AnthropicApiService directly for streaming support."))
    }

    fn estimate_tokens(&self, messages: &[ApiMessage]) -> usize {
        // Use client's estimate if available
        let claude_messages: Vec<crate::types::message::Message> = messages
            .iter()
            .map(|msg| {
                let content = if let Some(ref v) = msg.content {
                    v.as_str().unwrap_or("").to_string()
                } else {
                    String::new()
                };
                crate::types::message::Message::user(&content)
            })
            .collect();
        self.client.estimate_tokens(&claude_messages)
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn supports_streaming(&self) -> bool {
        false
    }
}

/// Convenience function to create ApiService from config
///
/// By default, this returns AnthropicApiService which supports streaming.
/// If you need legacy behavior, use AnthropicClient directly.
pub fn create_api_service(config: &crate::types::Config) -> Result<std::sync::Arc<dyn ApiService>> {
    // Use the new AnthropicApiService which supports streaming
    super::api::AnthropicApiService::from_config(config)
        .map(std::sync::Arc::new)
        .map(|s| s as std::sync::Arc<dyn ApiService>)
}
