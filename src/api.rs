//! API client (OpenAI compatible for llama.cpp)

use crate::types::{message::*, token::estimate_json_tokens};
use crate::types::Config;
use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{debug, error, warn};

/// API key rotation manager
#[derive(Debug, Clone)]
pub struct ApiKeyManager {
    keys: Vec<String>,
    current_index: Arc<Mutex<usize>>,
    base_url: String,
}

impl ApiKeyManager {
    /// Create a new key manager from configuration
    pub fn new(config: &Config) -> Result<Option<Self>> {
        let api_keys = if let Some(keys) = &config.api.api_keys {
            if !keys.is_empty() {
                keys.clone()
            } else {
                vec![]
            }
        } else if let Some(key) = &config.api.api_key {
            vec![key.clone()]
        } else {
            return Err(anyhow!("API key not set in config"));
        };

        if api_keys.is_empty() {
            return Err(anyhow!("No API keys provided"));
        }

        let base_url = config
            .api
            .base_url
            .as_ref()
            .map(|s| s.clone())
            .unwrap_or_else(|| "https://api.anthropic.com".to_string());

        debug!("Initialized API key manager with {} keys", api_keys.len());

        Ok(Some(Self {
            keys: api_keys,
            current_index: Arc::new(Mutex::new(0)),
            base_url,
        }))
    }

    /// Get the current API key
    pub fn get_current_key(&self) -> String {
        let index = *self.current_index.lock().unwrap();
        self.keys[index].clone()
    }

    /// Rotate to the next API key
    pub fn rotate_key(&self) -> String {
        let mut index = self.current_index.lock().unwrap();
        *index = (*index + 1) % self.keys.len();
        warn!("Rotated to API key {}/{}", *index + 1, self.keys.len());
        self.keys[*index].clone()
    }

    /// Get the base URL
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Get the number of available keys
    pub fn key_count(&self) -> usize {
        self.keys.len()
    }

    /// Mark the current key as failed and rotate
    pub fn mark_failed_and_rotate(&self) -> String {
        self.rotate_key()
    }
}

/// API client
pub struct AnthropicClient {
    client: Client,
    key_manager: ApiKeyManager,
    model: String,
    max_tokens: u32,
}

impl AnthropicClient {
    /// Create a new API client from configuration
    pub fn new(config: &Config) -> Result<Self> {
        let key_manager = ApiKeyManager::new(config)?
            .ok_or_else(|| anyhow!("API key manager initialization failed"))?;

        let model = config
            .api
            .model
            .as_ref()
            .map(|s| s.clone())
            .unwrap_or_else(|| "claude-3-5-sonnet-20241022".to_string());

        let max_tokens = config.api.max_tokens.unwrap_or(8192);

        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()?;

        Ok(Self {
            client,
            key_manager,
            model,
            max_tokens,
        })
    }

    /// Check if an error response indicates quota exceeded
    fn is_quota_error(error_text: &str) -> bool {
        let error_lower = error_text.to_lowercase();
        error_lower.contains("quota") ||
        error_lower.contains("limit") ||
        error_lower.contains("rate_limit") ||
        error_lower.contains("429") ||
        error_lower.contains("insufficient_quota")
    }

    /// Send a message to the API with automatic key rotation on quota errors
    pub async fn send_message(&self, messages: Vec<Message>) -> Result<ApiResponse> {
        let openai_messages = convert_messages(messages);

        let request = CreateMessageRequest {
            model: self.model.clone(),
            max_tokens: self.max_tokens as i32,
            messages: openai_messages,
            stream: false,
            temperature: Some(0.0),
        };

        // Use OpenAI compatible endpoint
        let endpoint = if self.key_manager.base_url().ends_with("/v1") {
            format!("{}/chat/completions", self.key_manager.base_url())
        } else {
            format!("{}/v1/chat/completions", self.key_manager.base_url())
        };

        debug!("Sending request to: {}", endpoint);

        let max_retries = self.key_manager.key_count();
        let mut last_error_msg = String::new();

        for attempt in 0..max_retries {
            let api_key = if attempt == 0 {
                self.key_manager.get_current_key()
            } else {
                warn!("Retrying with different API key (attempt {}/{})",
                    attempt + 1, max_retries);
                self.key_manager.mark_failed_and_rotate()
            };

            let response = self
                .client
                .post(&endpoint)
                .header("Authorization", format!("Bearer {}", api_key))
                .header("content-type", "application/json")
                .json(&request)
                .send()
                .await;

            match response {
                Ok(resp) => {
                    debug!("Response status: {}", resp.status());

                    if !resp.status().is_success() {
                        let error_text = resp.text().await?;
                        error!("API error: {}", error_text);
                        last_error_msg = error_text.clone();

                        // Check if it's a quota error and we can retry
                        if attempt < max_retries - 1 && Self::is_quota_error(&error_text) {
                            warn!("Quota error detected, rotating API key...");
                            continue;
                        }

                        return Err(anyhow!("API error: {}", error_text));
                    }

                    let openai_response: OpenAIResponse = resp.json().await?;
                    return Ok(ApiResponse::from_openai(openai_response));
                }
                Err(e) => {
                    last_error_msg = e.to_string();
                    warn!("Request failed: {}, rotating API key...", last_error_msg);
                    if attempt < max_retries - 1 {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
            }
        }

        Err(anyhow!("All API keys failed. Last error: {}",
            if last_error_msg.is_empty() { "Unknown error" } else { &last_error_msg }))
    }

    /// Estimate token usage for a set of messages
    pub fn estimate_tokens(&self, messages: &[Message]) -> usize {
        messages
            .iter()
            .map(|msg| estimate_json_tokens(&serde_json::to_value(msg).unwrap()))
            .sum()
    }
}

/// OpenAI compatible request
#[derive(Debug, Serialize)]
struct CreateMessageRequest {
    model: String,
    max_tokens: i32,
    messages: Vec<OpenAIMessage>,
    stream: bool,
    temperature: Option<f32>,
}

/// OpenAI message format
#[derive(Debug, Serialize)]
struct OpenAIMessage {
    role: String,
    content: String,
}

/// OpenAI compatible response
#[derive(Debug, Deserialize)]
struct OpenAIResponse {
    pub id: String,
    pub choices: Vec<OpenAIChoice>,
    pub usage: Option<OpenAIUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAIChoice {
    pub index: usize,
    pub finish_reason: Option<String>,
    pub message: OpenAIMessageResponse,
}

#[derive(Debug, Deserialize)]
struct OpenAIMessageResponse {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct OpenAIUsage {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
}

/// Response from the API (unified)
#[derive(Debug, Deserialize)]
pub struct ApiResponse {
    pub id: String,
    #[serde(rename = "type")]
    pub response_type: String,
    pub role: String,
    pub content: Vec<ContentBlock>,
    #[serde(default)]
    pub stop_reason: Option<String>,
    pub usage: Option<OpenAIUsage>,
}

impl ApiResponse {
    /// Convert OpenAI response to unified ApiResponse
    fn from_openai(resp: OpenAIResponse) -> Self {
        let choice = resp.choices.into_iter().next();
        let text = choice.as_ref().map(|c| c.message.content.clone()).unwrap_or_default();
        let stop_reason = choice.and_then(|c| c.finish_reason);

        Self {
            id: resp.id,
            response_type: "message".to_string(),
            role: "assistant".to_string(),
            content: vec![ContentBlock::Text { text }],
            stop_reason,
            usage: resp.usage,
        }
    }

    /// Extract the assistant's text response
    pub fn text_content(&self) -> Option<String> {
        self.content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
            .into()
    }

    /// Extract tool uses from the response
    pub fn tool_uses(&self) -> Vec<(String, String, serde_json::Value)> {
        self.content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolUse { id, name, input } => {
                    Some((id.clone(), name.clone(), input.clone()))
                }
                _ => None,
            })
            .collect()
    }
}

fn convert_messages(messages: Vec<Message>) -> Vec<OpenAIMessage> {
    messages
        .into_iter()
        .map(|msg| {
            let content = msg
                .content
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    ContentBlock::ToolResult { content, .. } => Some(content.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");

            OpenAIMessage {
                role: match msg.role {
                    Role::System => "system".to_string(),
                    Role::User => "user".to_string(),
                    Role::Assistant => "assistant".to_string(),
                },
                content,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_conversion() {
        let user_msg = Message::user("Hello");
        let api_msg = convert_messages(vec![user_msg]);
        assert_eq!(api_msg[0].role, "user");
        assert_eq!(api_msg[0].content, "Hello");
    }
}
