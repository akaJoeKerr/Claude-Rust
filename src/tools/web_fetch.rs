//! WebFetchTool - Fetch and parse web pages

use crate::types::ToolContext;
use crate::types::ToolInput;
use crate::types::ToolOutput;
use crate::types::ToolResult;
use crate::types::Tool as ToolTrait;
use crate::types::PermissionMode;
use async_trait::async_trait;
use serde_json::json;
use anyhow::{Result, Context};

/// WebFetchTool for fetching and parsing web pages
pub struct WebFetchTool {
    timeout_secs: u64,
    user_agent: String,
}

impl WebFetchTool {
    pub fn new() -> Self {
        Self {
            timeout_secs: 30,
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36".to_string(),
        }
    }

    pub fn with_timeout(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    pub fn with_user_agent(mut self, user_agent: String) -> Self {
        self.user_agent = user_agent;
        self
    }

    async fn fetch_url(&self, url: &str) -> Result<WebFetchResult> {
        let start_time = std::time::Instant::now();
        
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(self.timeout_secs))
            .build()
            .context("Failed to build HTTP client")?;

        let response = client
            .get(url)
            .header("User-Agent", &self.user_agent)
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            .send()
            .await
            .context(format!("Failed to fetch URL: {}", url))?;

        let status = response.status();
        let headers = response.headers().clone();
        
        if !status.is_success() {
            return Ok(WebFetchResult {
                url: url.to_string(),
                success: false,
                status_code: status.as_u16(),
                content: String::new(),
                content_type: headers.get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("unknown")
                    .to_string(),
                error: Some(format!("HTTP error: {}", status)),
                duration_ms: start_time.elapsed().as_millis(),
                title: None,
                metadata: None,
            });
        }

        let content_bytes = response
            .bytes()
            .await
            .context("Failed to read response body")?;

        let content_type = headers.get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_string();

        // Detect encoding
        let content = if content_type.contains("charset=utf") || content_type.contains("charset=UTF") {
            String::from_utf8_lossy(&content_bytes).to_string()
        } else if content_type.contains("charset=gbk") || content_type.contains("charset=GB2312") {
            // Try to decode as GBK for Chinese sites
            let (decoded, _, _) = encoding_rs::GBK.decode(&content_bytes);
            decoded.into_owned()
        } else {
            String::from_utf8_lossy(&content_bytes).to_string()
        };

        // Extract title from HTML
        let title = self.extract_title(&content);

        // Parse content as markdown if HTML
        let parsed_content = if content_type.contains("text/html") {
            self.html_to_markdown(&content)
        } else {
            content
        };

        let content_type_clone = content_type.clone();

        Ok(WebFetchResult {
            url: url.to_string(),
            success: true,
            status_code: status.as_u16(),
            content: parsed_content,
            content_type: content_type_clone,
            error: None,
            duration_ms: start_time.elapsed().as_millis(),
            title,
            metadata: Some(json!({
                "content_length": content_bytes.len(),
                "is_pdf": content_type.contains("pdf"),
                "is_html": content_type.contains("html"),
            })),
        })
    }

    /// Extract title from HTML
    fn extract_title(&self, html: &str) -> Option<String> {
        let title_regex = regex::Regex::new(r"<title[^>]*>(.*?)</title>").ok()?;
        title_regex
            .captures(html)
            .and_then(|caps| caps.get(1))
            .map(|m| html_entity_decode(m.as_str().trim()))
    }

    /// Convert HTML to simplified markdown
    fn html_to_markdown(&self, html: &str) -> String {
        let mut markdown = String::new();
        let mut in_code_block = false;
        let mut in_pre = false;
        let mut skip_next = false;

        for line in html.lines() {
            let line = line.trim();
            
            // Skip script and style tags
            if line.starts_with("<script") || line.starts_with("<style") {
                in_pre = true;
                continue;
            }
            if line.starts_with("</script>") || line.starts_with("</style>") {
                in_pre = false;
                continue;
            }
            if in_pre {
                continue;
            }

            // Handle code blocks
            if line.contains("<pre") || line.contains("<code") {
                in_code_block = true;
                markdown.push_str("```\n");
                continue;
            }
            if line.contains("</pre>") || line.contains("</code>") {
                in_code_block = false;
                markdown.push_str("```\n");
                continue;
            }
            if in_code_block {
                markdown.push_str(line);
                markdown.push('\n');
                continue;
            }

            // Skip HTML tags and extract text
            let cleaned = self.remove_html_tags(line);
            if !cleaned.trim().is_empty() {
                markdown.push_str(&cleaned);
                markdown.push('\n');
            }
        }

        markdown
    }

    /// Simple HTML tag removal
    fn remove_html_tags(&self, html: &str) -> String {
        let mut result = String::new();
        let mut in_tag = false;

        for ch in html.chars() {
            if ch == '<' {
                in_tag = true;
            } else if ch == '>' {
                in_tag = false;
            } else if !in_tag {
                result.push(ch);
            }
        }

        // Replace entities
        html_entity_decode(&result).trim().to_string()
    }
}

impl Default for WebFetchTool {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of web fetch
#[derive(Debug, Clone, serde::Serialize)]
pub struct WebFetchResult {
    /// URL that was fetched
    pub url: String,
    
    /// Success status
    pub success: bool,
    
    /// HTTP status code
    pub status_code: u16,
    
    /// Content (parsed as markdown if HTML)
    pub content: String,
    
    /// Content type from response headers
    pub content_type: String,
    
    /// Error message if failed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    
    /// Request duration in milliseconds
    pub duration_ms: u128,
    
    /// Extracted page title
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    
    /// Additional metadata
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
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

#[async_trait]
impl ToolTrait for WebFetchTool {
    fn name(&self) -> &'static str {
        "web_fetch"
    }

    fn description(&self) -> &'static str {
        "Fetch content from a URL and parse it as markdown (if HTML). Useful for reading documentation, articles, or any web content."
    }

    fn input_schema(&self) -> ToolInput {
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "The URL to fetch"
                }
            },
            "required": ["url"]
        })
    }

    async fn execute(&self, input: ToolInput, _ctx: &ToolContext) -> ToolResult {
        let url = input
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing 'url' field".to_string());

        match url {
            Ok(u) => {
                match self.fetch_url(u).await {
                    Ok(result) => ToolResult::Success(json!(result)),
                    Err(e) => ToolResult::Error(format!("Failed to fetch URL: {}", e)),
                }
            }
            Err(e) => ToolResult::Error(e),
        }
    }

    fn is_read_only(&self, _input: &ToolInput) -> bool {
        true // Web fetching is read-only
    }

    fn is_destructive(&self, _input: &ToolInput) -> bool {
        false
    }

    fn requires_permission(&self, _input: &ToolInput) -> bool {
        false
    }

    fn search_hint(&self) -> Option<&'static str> {
        Some("web fetch download http https url page")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_web_fetch() {
        let tool = WebFetchTool::new();
        let input = json!({"url": "https://example.com"});
        let ctx = ToolContext::new(
            std::path::PathBuf::from("."),
            PermissionMode::Default,
        );

        let result = tool.execute(input, &ctx).await;
        assert!(result.is_success());
    }

    #[test]
    fn test_html_entity_decode() {
        let decoded = html_entity_decode("&lt;test&gt;");
        assert_eq!(decoded, "<test>");
    }

    #[test]
    fn test_html_tag_removal() {
        let tool = WebFetchTool::new();
        let cleaned = tool.remove_html_tags("<p>Hello <strong>world</strong></p>");
        assert!(cleaned.contains("Hello") && cleaned.contains("world"));
        assert!(!cleaned.contains("<"));
    }
}
