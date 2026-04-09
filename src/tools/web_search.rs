//! WebSearchTool - Search the web using DuckDuckGo

use crate::types::ToolContext;
use crate::types::ToolInput;
use crate::types::ToolOutput;
use crate::types::ToolResult;
use crate::types::Tool as ToolTrait;
use crate::types::PermissionMode;
use async_trait::async_trait;
use serde_json::json;
use anyhow::{Result, Context};
use regex::Regex;

/// SearchResult - A single search result
#[derive(Debug, Clone, serde::Serialize)]
pub struct SearchResult {
    /// Title of the result
    pub title: String,
    
    /// URL of the result
    pub url: String,
    
    /// Snippet/summary of the result
    pub snippet: String,
    
    /// Relevance score (0-100)
    pub relevance_score: u8,
}

/// WebSearchTool for searching the web via DuckDuckGo
pub struct WebSearchTool {
    num_results: usize,
    timeout_secs: u64,
}

impl WebSearchTool {
    pub fn new() -> Self {
        Self {
            num_results: 10,
            timeout_secs: 30,
        }
    }

    pub fn with_num_results(mut self, num: usize) -> Self {
        self.num_results = num.min(10); // Max 10 results
        self
    }

    pub fn with_timeout(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Search DuckDuckGo
    async fn search_duckduckgo(&self, query: &str) -> Result<WebSearchResult> {
        let start_time = std::time::Instant::now();

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(self.timeout_secs))
            .build()
            .context("Failed to build HTTP client")?;

        // Use DuckDuckGo HTML results page
        let url = format!(
            "https://html.duckduckgo.com/html/?q={}",
            urlencoding::encode(query)
        );

        let response = client
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .send()
            .await
            .context("Failed to perform search")?;

        if !response.status().is_success() {
            return Ok(WebSearchResult {
                query: query.to_string(),
                results: vec![],
                total_results: 0,
                duration_ms: start_time.elapsed().as_millis(),
                error: Some(format!("HTTP {}", response.status())),
            });
        }

        let html = response.text().await.context("Failed to read response")?;
        let results = self.parse_duckduckgo_results(&html);
        let total_results = results.len();

        Ok(WebSearchResult {
            query: query.to_string(),
            results,
            total_results,
            duration_ms: start_time.elapsed().as_millis(),
            error: None,
        })
    }

    /// Parse DuckDuckGo HTML response
    fn parse_duckduckgo_results(&self, html: &str) -> Vec<SearchResult> {
        let mut results = Vec::new();

        // DuckDuckGo result class: .result
        let result_regex = Regex::new(r#"<div[^>]*class="result"[^>]*>(.*?)</div>"#).unwrap();
        let link_regex = Regex::new(r#"<a[^>]*href="([^"]*)"[^>]*>(.*?)</a>"#).unwrap();
        let snippet_regex = Regex::new(r#"<a[^>]*class="result__snippet"[^>]*>(.*?)</a>"#).unwrap();

        for result_match in result_regex.captures_iter(html).take(self.num_results) {
            if let Some(result_html) = result_match.get(1) {
                let result_html = result_html.as_str();

                // Extract title and URL
                let mut url = String::new();
                let mut title = String::new();
                if let Some(caps) = link_regex.captures(result_html) {
                    url = caps.get(1).unwrap().as_str().to_string();
                    title = html_entity_decode(caps.get(2).unwrap().as_str());
                    title = strip_html_tags(&title);
                }

                // Extract snippet
                let mut snippet = String::new();
                if let Some(caps) = snippet_regex.captures(result_html) {
                    snippet = html_entity_decode(caps.get(1).unwrap().as_str());
                }

                // Clean URL (remove DuckDuckGo redirect)
                url = self.clean_duckduckgo_url(&url);

                if !url.is_empty() && url.starts_with("http") {
                    results.push(SearchResult {
                        title: title.trim().to_string(),
                        url,
                        snippet: snippet.trim().to_string(),
                        relevance_score: 80, // Default relevance
                    });
                }
            }
        }

        results
    }

    /// Clean DuckDuckGo redirect URLs
    fn clean_duckduckgo_url(&self, url: &str) -> String {
        if url.starts_with("/l/?uddg=") {
            // Extract actual URL from redirect
            if let Some(start) = url.find("uddg=") {
                let encoded = &url[start + 5..];
                if let Some(end) = encoded.find('&') {
                    if let Ok(decoded) = urlencoding::decode(&encoded[..end]) {
                        return decoded.to_string();
                    }
                }
            }
        }
        url.to_string()
    }
}

impl Default for WebSearchTool {
    fn default() -> Self {
        Self::new()
    }
}

/// WebSearchResult - Complete search result
#[derive(Debug, Clone, serde::Serialize)]
pub struct WebSearchResult {
    /// Search query
    pub query: String,
    
    /// Search results
    pub results: Vec<SearchResult>,
    
    /// Total number of results
    pub total_results: usize,
    
    /// Search duration in milliseconds
    pub duration_ms: u128,
    
    /// Error message if failed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[async_trait]
impl ToolTrait for WebSearchTool {
    fn name(&self) -> &'static str {
        "web_search"
    }

    fn description(&self) -> &'static str {
        "Search the web using DuckDuckGo and return results with titles, URLs, and snippets. Useful for finding information, documentation, or websites."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query"
                },
                "num_results": {
                    "type": "number",
                    "description": "Number of results to return (1-10)",
                    "default": 10
                }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let query = match input
            .get("query")
            .and_then(|v| v.as_str())
        {
            Some(q) => q,
            None => return ToolResult::Error("Missing 'query' field".to_string()),
        };

        let num = input
            .get("num_results")
            .and_then(|v| v.as_u64())
            .unwrap_or(10);

        // Create tool with requested num_results
        let tool = Self {
            num_results: num as usize,
            timeout_secs: self.timeout_secs,
        };

        match tool.search_duckduckgo(query).await {
            Ok(result) => ToolResult::Success(json!(result)),
            Err(e) => ToolResult::Error(format!("Search failed: {}", e)),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        true
    }

    fn is_destructive(&self, _input: &ToolInput) -> bool {
        false
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("web search duckduckgo google bing find")
    }
}

/// Decode HTML entities
fn html_entity_decode(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "...")
}

/// Strip HTML tags
fn strip_html_tags(html: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    re.replace_all(html, "").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_entity_decode() {
        let decoded = html_entity_decode("&lt;test&gt; &amp; more");
        assert_eq!(decoded, "<test> & more");
    }

    #[test]
    fn test_strip_html_tags() {
        let stripped = strip_html_tags("<p>Hello <strong>world</strong></p>");
        assert_eq!(stripped, "Hello world");
    }

    #[tokio::test]
    async fn test_web_search() {
        let tool = WebSearchTool::new();
        let input = json!({"query": "Rust programming", "num_results": 3});
        let ctx = ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        );

        let result = tool.execute(input, &ctx).await;
        // Note: This test makes actual network calls, may fail in isolation
        println!("Search test result: {:?}", result);
        // assert!(result.is_success());
    }
}
