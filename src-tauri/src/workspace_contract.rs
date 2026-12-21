//! Agent Workspace Contract — Rust types
//! Re-exports from the shared ai-core-contracts crate with local aliases.
//!
//! This module delegates to the canonical AI Core OS contracts.
//! Local aliases are provided for backward compatibility with
//! Studio OS's existing code that uses different type names.

use ai_core_contracts::*;

// Re-export all shared types
pub use ai_core_contracts::*;

// ─── Local Aliases for Backward Compatibility ─────────────────────────────

// Studio OS originally used these names; map them to shared types
pub type ExtractedStructure = StructuredPage;
pub type ExtractedLink = LinkInfo;

// Re-export the contract version
pub const CONTRACT_VERSION: &str = ai_core_contracts::CONTRACT_VERSION;
