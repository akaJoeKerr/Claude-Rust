//! Agent system - types, permissions, and coordination
//!
//! Implements:
//! - Agent types (build, plan, test, general, custom)
//! - Tool permission management
//! - Agent coordination

pub mod permission;
pub mod coordinator;

pub use permission::{AgentPermissionManager, AgentToolPermission, AgentType};
pub use coordinator::{Agent, AgentCoordinator};
