//! Web UI server for Claude.rs - Similar to Ollama's web interface
//! Features: Chat interface, workflow visualization, config management
//! Dynamic model configuration for custom providers and local models

use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse, Json, Response},
    routing::{get, post, delete},
    Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower_http::{
    cors::CorsLayer,
    services::ServeDir,
};
use std::net::SocketAddr;
use std::io::ErrorKind;
use chrono::Utc;
use anyhow::anyhow;

use crate::types::Config;

// Custom model configuration
#[derive(Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub model_id: String,
    pub provider: String,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

// Web server state
#[derive(Clone)]
struct WebAppState {
    config: Arc<Config>,
    sessions: Arc<Mutex<HashMap<String, ChatSession>>>,
    models: Arc<Mutex<Vec<ModelConfig>>>,
}

#[derive(Clone, Serialize)]
struct ChatSession {
    id: String,
    messages: Vec<ChatMessage>,
    created_at: String,
}

#[derive(Clone, Serialize)]
struct ChatMessage {
    id: String,
    role: String,
    content: String,
    timestamp: String,
}

#[derive(Serialize, Deserialize)]
struct ChatRequest {
    message: String,
    model: Option<String>,
}

#[derive(Serialize)]
struct ChatResponse {
    response: String,
    model: String,
    tool_calls: Vec<serde_json::Value>,
    session_id: String,
}

pub struct WebUIServer {
    addr: SocketAddr,
    state: WebAppState,
}

impl WebUIServer {
    pub fn new(config: Arc<Config>, port: u16) -> Self {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        
        // Initialize with default models
        let default_models = vec![
            ModelConfig {
                id: String::from("minimax-free"),
                name: String::from("MiniMax M2.5 (Free)"),
                base_url: String::from("https://openrouter.ai/api/v1"),
                api_key: config.api.api_key.as_ref().unwrap_or(&String::from("")).clone(),
                model_id: String::from("minimax/minimax-m2.5:free"),
                provider: String::from("OpenRouter"),
                max_tokens: Some(8192),
                temperature: Some(0.0),
            },
            ModelConfig {
                id: String::from("qwen-free"),
                name: String::from("Qwen3.6 Plus (Free)"),
                base_url: String::from("https://openrouter.ai/api/v1"),
                api_key: config.api.api_key.as_ref().unwrap_or(&String::from("")).clone(),
                model_id: String::from("qwen/qwen3.6-plus:free"),
                provider: String::from("OpenRouter"),
                max_tokens: Some(8192),
                temperature: Some(0.0),
            },
        ];
        
        let state = WebAppState {
            config,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            models: Arc::new(Mutex::new(default_models)),
        };
        
        Self {
            addr,
            state,
        }
    }
    
    pub async fn run(&self) -> anyhow::Result<()> {
        use tokio::signal;
        
        let app = Router::new()
            .route("/", get(index))
            .route("/api/chat", post(chat_handler))
            .route("/api/config", get(get_config))
            .route("/api/sessions", get(list_sessions))
            .route("/api/sessions/:id", get(get_session))
            .route("/api/models", get(list_models))
            .route("/api/models", post(add_model))
            .route("/api/models/:id", get(get_model))
            .route("/api/models/:id", post(updateModel))
            .route("/api/models/:id", delete(deleteModel))
            .nest_service("/static", ServeDir::new("static"))
            .layer(CorsLayer::permissive())
            .with_state(self.state.clone());
        
        // Try to start with configured port, fallback to alternative ports if occupied
        let ports_to_try: Vec<u16> = vec![self.addr.port(), 8080, 8081, 8082, 8083];
        let mut final_listener = None;
        
        println!("🚀 Starting Claude.rs Web UI...");
        
        for port in ports_to_try {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    final_listener = Some(listener);
                    println!("✓ Server successfully started on http://{}", addr);
                    break;
                }
                Err(e) if e.kind() == ErrorKind::AddrInUse => {
                    eprintln!("⚠️  Port {} is busy, trying next port...", port);
                    continue;
                }
                Err(e) => {
                    return Err(e.into());
                }
            }
        }
        
        let listener = final_listener.ok_or_else(|| anyhow!(
            "====================\nUnable to start Web UI server!\nPorts {}, 8080, 8081, 8082, 8083 are all occupied!\nPlease check if other services占用these ports.\n====================",
            self.addr.port()
        ))?;
        
        println!("📱 Open your browser to use Claude.rs web interface");
        println!("🛑 Press Ctrl+C to stop the server");
        println!();
        
        // Setup Ctrl+C handler for graceful shutdown
        let ctrl_c = signal::ctrl_c();
        
        // Start axum server with graceful shutdown
        tokio::select! {
            _ = ctrl_c => {
                println!("\n\n🛑 Received Ctrl+C, gracefully shutting down...");
            }
            result = axum::serve(listener, app) => {
                result?;
            }
        }
        
        Ok(())
    }
}

// Static HTML with enhanced model configuration
async fn index() -> Html<String> {
    Html(include_str!("web_ui.html").to_string())
}

async fn chat_handler(
    State(state): State<WebAppState>,
    Json(req): Json<ChatRequest>,
) -> Json<ChatResponse> {
    let model_id = req.model.unwrap_or_else(|| String::from("minimax-free"));
    let model = {
        let models = state.models.lock().unwrap();
        models.iter().find(|m| &m.id == &model_id).cloned()
    };
    
    let response_response = if let Some(m) = model {
        // Try to call the actual API
        call_llm_api(&m, &req.message).await
    } else {
        Ok(format!(
            "Demo response: Model '{}' not found. Your message: {}",
            model_id, req.message
        ))
    };
    
    let response_content = response_response.unwrap_or_else(|e| format!("Error: {}", e));
    
    Json(ChatResponse {
        response: response_content,
        model: model_id,
        tool_calls: vec![],
        session_id: String::from("default"),
    })
}

async fn call_llm_api(model: &ModelConfig, message: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let client = reqwest::Client::new();
    let api_url = format!("{}/chat/completions", model.base_url.trim_end_matches('/'));
    
    let payload = serde_json::json!({
        "model": model.model_id,
        "messages": [{"role": "user", "content": message}],
        "max_tokens": model.max_tokens.unwrap_or(8192),
        "temperature": model.temperature.unwrap_or(0.0),
        "stream": false
    });
    
    let resp = client
        .post(&api_url)
        .header("Authorization", format!("Bearer {}", model.api_key))
        .header("Content-Type", "application/json")
        .json(&payload)
        .send()
        .await?;
    
    let json_resp: serde_json::Value = resp.json().await?;
    
    let content = json_resp["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("No response from API")?;
    
    Ok(content.to_string())
}

async fn get_config(State(state): State<WebAppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(&*state.config).unwrap_or_default())
}

async fn list_sessions(State(state): State<WebAppState>) -> Json<Vec<ChatSession>> {
    let sessions = state.sessions.lock().unwrap();
    let session_list: Vec<_> = sessions.values().cloned().collect();
    Json(session_list)
}

async fn get_session(
    State(state): State<WebAppState>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let sessions = state.sessions.lock().unwrap();
    if let Some(session) = sessions.get(&id) {
        Json(serde_json::to_value(&session).unwrap_or_default())
    } else {
        let empty_session = ChatSession {
            id: id.to_string(),
            messages: vec![],
            created_at: Utc::now().to_rfc3339(),
        };
        Json(serde_json::to_value(&empty_session).unwrap_or_default())
    }
}

async fn list_models(State(state): State<WebAppState>) -> Json<Vec<ModelConfig>> {
    let models = state.models.lock().unwrap();
    Json(models.clone())
}

async fn get_model(
    State(state): State<WebAppState>,
    Path(id): Path<String>,
) -> Json<Option<ModelConfig>> {
    let models = state.models.lock().unwrap();
    if let Some(model) = models.iter().find(|m| &m.id == &id.to_string()) {
        Json(Some(model.clone()))
    } else {
        Json(None)
    }
}

async fn add_model(
    State(state): State<WebAppState>,
    Json(model): Json<ModelConfig>,
) -> Json<serde_json::Value> {
    let mut models = state.models.lock().unwrap();
    models.push(model);
    Json(serde_json::json!({"status": "success", "message": "Model added"}))
}

async fn updateModel(
    State(state): State<WebAppState>,
    Path(id): Path<String>,
    Json(model): Json<ModelConfig>,
) -> Json<serde_json::Value> {
    let mut models = state.models.lock().unwrap();
    if let Some(m) = models.iter_mut().find(|m| &m.id == &id.to_string()) {
        *m = model;
        Json(serde_json::json!({"status": "success", "message": "Model updated"}))
    } else {
        Json(serde_json::json!({"status": "error", "message": "Model not found"}))
    }
}

async fn deleteModel(
    State(state): State<WebAppState>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let mut models = state.models.lock().unwrap();
    let original_len = models.len();
    models.retain(|m| &m.id != &id.to_string());
    
    if models.len() < original_len {
        Json(serde_json::json!({"status": "success", "message": "Model deleted"}))
    } else {
        Json(serde_json::json!({"status": "error", "message": "Model not found"}))
    }
}
