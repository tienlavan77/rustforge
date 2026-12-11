//! Shared project filesystem service and safety policies.
//! Service filesystem dùng chung cho project và các policy bảo vệ đường dẫn.

pub(crate) mod agent_workspace;
pub mod checksum;
pub mod error;
pub mod excerpt;
pub mod model;
pub mod path_policy;
pub(crate) mod search;
pub mod service;
pub use model::SearchScope;

pub mod workspace_transaction;
