//! Persistent project-scoped chat sessions backed by JSONL message files.
//! Session chat bền vững theo project, lưu message bằng file JSONL.

pub(crate) mod checkpoint;
pub(crate) mod context;
pub(crate) mod continuation;
pub mod events;
pub mod handler;
pub(crate) mod history_reader;
mod message_store;
pub mod model;
mod repository;
pub mod service;
pub mod timeline;
pub mod usage;
pub(crate) mod user_message_index;

pub use message_store::validate_id;
pub use model::{ChatSession, ChatTurn, CreateChatSession};
pub use service::ChatSessionService;
