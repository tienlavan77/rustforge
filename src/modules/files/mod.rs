//! Shared project filesystem service and safety policies.
//! Service filesystem dùng chung cho project và các policy bảo vệ đường dẫn.

pub(crate) mod agent_workspace;
pub mod checksum;
mod cli_auth;
pub mod error;
pub mod excerpt;
pub(crate) mod logging;
pub mod model;
pub mod path_policy;
pub(crate) mod search;
pub mod service;
pub use model::SearchScope;

pub mod workspace_transaction;

pub(crate) mod distribution;
