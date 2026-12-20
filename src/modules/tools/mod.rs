//! Shared deterministic tools for indexed, disk and staged project data.
//! Tool deterministic dùng chung cho dữ liệu project đã index, trên đĩa và staged.

pub mod code_grep;
pub mod code_read;
pub mod code_read_daemon;
pub mod code_search;
pub mod edit_overlay;
pub mod execution;
pub mod file_read;
pub mod node_execution;
pub(crate) mod session_history;
pub mod skill_search;

pub mod edit_commit;
mod edit_patch;
