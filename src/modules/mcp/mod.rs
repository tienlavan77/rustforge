//! Local MCP stdio server for trusted skill discovery and loading.
//! MCP stdio server cục bộ cho discovery và load skill đáng tin cậy.

pub mod admin;
pub mod agent_edits;
pub mod agent_session;
pub mod audit;
mod backup;
pub mod error;
pub mod http;
mod integrity;
mod operations;
pub(crate) mod persistence;
mod policy;
pub mod registry;
pub mod server;
