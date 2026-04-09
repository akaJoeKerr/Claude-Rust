//! Services layer - abstracted from Claude Code services/
//!
//! Implements:
//! - API client abstraction
//! - MCP client management
//! - Policy limits (future)
//! - Remote session handling (future)

use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::RwLock;

pub mod adapter;
pub mod api;
pub mod mcp_client;
pub mod mcp_server;

pub use api::ApiService;
pub use adapter::{AnthropicApiAdapter, create_api_service};
pub use mcp_client::{McpClient, ServerCapabilities, Resource, Tool, InitializeResult};
pub use mcp_server::{McpServer, ServerInfo, ServerCapabilities as ServerCapabilitiesFull};

/// Service factory pattern for dependency injection (from OpenCode Effect patterns)
pub trait ServiceFactory: Send + Sync {
    type ServiceType: Send + Sync;

    fn create(&self) -> Self::ServiceType;
    fn name(&self) -> &'static str;
}

/// Service manager for centralized service lifecycle
pub struct ServiceManager {
    api: Arc<dyn api::ApiService>,
    mcp: Arc<RwLock<McpConnectionManager>>,
}

/// MCP connection manager
pub struct McpConnectionManager {
    clients: HashMap<String, Arc<McpClient>>,
}

impl McpConnectionManager {
    pub fn new() -> Self {
        Self {
            clients: HashMap::new(),
        }
    }

    pub async fn add_server(&mut self, name: String, client: Arc<McpClient>) {
        self.clients.insert(name, client);
    }

    pub fn get_client(&self, name: &str) -> Option<Arc<McpClient>> {
        self.clients.get(name).cloned()
    }
}

impl ServiceManager {
    pub fn new(api: Arc<dyn api::ApiService>) -> Self {
        Self {
            api,
            mcp: Arc::new(RwLock::new(McpConnectionManager::new())),
        }
    }

    pub fn api(&self) -> Arc<dyn api::ApiService> {
        self.api.clone()
    }

    pub async fn mcp(&self) -> Arc<RwLock<McpConnectionManager>> {
        self.mcp.clone()
    }
}
