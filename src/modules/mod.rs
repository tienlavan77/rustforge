//! Business modules for authentication, projects, files, health, and settings.
//! Các module nghiệp vụ cho authentication, project, file, health và settings.

// Business modules
// Các module nghiệp vụ của ứng dụng.

pub(crate) mod agent;
pub mod agent_profiles;
pub mod appsettings;
pub mod auth;
pub mod chat_sessions;
pub mod code_index;
pub mod files;
pub mod git;
pub mod health;
pub mod mcp;
pub mod projects;
pub mod roles;
pub mod skills;
pub mod tools;
pub mod users;

pub(crate) mod distribution;
