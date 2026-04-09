//! Permission module - ARITY-based path permissions
//!
//! Learning from OpenCode src/permission/

pub mod arity;

pub use arity::{ArityRule, ArityTable, PathPattern};
