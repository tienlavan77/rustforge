//! Admin-managed agent profiles and optimistic CRUD persistence.
//! Hồ sơ agent do Admin quản lý và CRUD với kiểm soát cạnh tranh lạc quan.

mod handler;
mod model;
pub(crate) mod repository;
mod service;

pub use handler::routes;
pub(crate) use model::AgentProfileRecord;
pub use model::{CreateAgentProfile, UpdateAgentProfile};
pub use service::AgentProfileService;

pub mod binding;
pub mod chat;
pub(crate) mod chat_tools;
pub(crate) mod chat_transport;
pub(crate) mod context_budget;
pub mod gateway;
pub mod invoke;
pub mod packet;

#[cfg(test)]
mod tests;
