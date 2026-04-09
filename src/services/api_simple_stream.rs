//! Simple streaming implementation to replace complex unfold usage
//!
//! This provides a simplified streaming implementation for the API service.

use anyhow::Context;
use futures::Stream;
use std::pin::Pin;
use super::{StreamChunk, ApiResponse, ApiUsage, ToolCall, ApiMessage, json};

use tokio::sync::Mutex;

/// Simple streaming implementation
pub struct SimpleStream {
    chunks: Vec<StreamChunk>,
    index: usize,
}

impl SimpleStream {
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            index: 0,
        }
    }

    pub fn add_chunk(&mut self, chunk: StreamChunk) {
        self.chunks.push(chunk);
    }
}

impl Stream for SimpleStream {
    type Item = Result<StreamChunk>;

    fn poll_next(
        self: Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.index < this.chunks.len() {
            let chunk = this.chunks[this.index].clone();
            this.index += 1;
            return std::task::Poll::Ready(Some(Ok(chunk)));
        }
        std::task::Poll::Ready(None)
    }
}

/// Simple streaming API response
pub struct SimpleStreamResponse {
    pub chunks: Vec<StreamChunk>,
}

impl SimpleStreamResponse {
    pub fn parse_sse(text: &str) -> Self {
        let mut chunks = Vec::new();

        for line in text.lines() {
            if !line.starts_with("data: ") {
                continue;
            }

            let data = &line[6..];

            if data == "[DONE]" {
                chunks.push(StreamChunk {
                    delta: String::new(),
                    tool_calls: Vec::new(),
                    finish_reason: Some("stop".to_string()),
                });
                break;
            }

            if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(choices) = json_value["choices"].as_array() {
                    if let Some(choice) = choices.first() {
                        let delta = &choice["delta"];
                        let content = delta["content"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();

                        let finish_reason = choice["finish_reason"]
                            .as_str()
                            .map(String::from);

                        let tool_calls = delta["tool_calls"]
                            .as_array()
                            .map(|calls| {
                                calls.iter().filter_map(|call| {
                                    Some(ToolCall::new(
                                        call["index"].as_u64().unwrap_or(0).to_string(),
                                        call["function"]["name"].as_str().unwrap_or(""),
                                        call["function"]["arguments"].as_str().unwrap_or("")
                                    ))
                                }).collect()
                            })
                            .unwrap_or_default();

                        if !content.is_empty() || !tool_calls.is_empty() || finish_reason.is_some() {
                            chunks.push(StreamChunk {
                                delta: content,
                                tool_calls,
                                finish_reason,
                            });
                        }
                    }
                }
            }
        }

        Self { chunks }
    }
}
