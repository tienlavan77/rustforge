// ForgeRust Backend Library
// Thư viện chính của backend ForgeRust.

pub mod app_state;
pub mod bootstrap;
pub mod cli;
pub mod config;
pub mod infrastructure;
pub mod modules;
pub mod server;
pub mod shared;
pub mod worker;

// Trusted host verification API; no model-visible capability or configuration bypass.
// API kiểm chứng host tin cậy; không cấp capability cho model hoặc bypass cấu hình.
pub use modules::agent::acceptance::{ReadContract, ReadVerdict, verify_native};

/// Bounded wire validation API; a valid stream does not authenticate its sender.
/// API kiểm tra wire bounded; stream hợp lệ không xác thực người gửi.
pub use modules::agent::acceptance::host_evidence;

// Internal control-plane embedding API; does not add an HTTP or MCP route.
// API tích hợp control-plane nội bộ; không thêm route HTTP hoặc MCP.
pub use modules::agent::acceptance::cancel_evidence::CancelCase;
pub use modules::agent::acceptance::host_authorization::{
    NativeIssuer, NativeRunScope, Profile as NativeHostProfile,
};
pub use modules::agent::acceptance::live_runner::{
    AcceptanceReport, AcceptanceRunner, Approval as NativeAcceptanceApproval,
    Manifest as NativeAcceptanceManifest, RunnerConfig,
};
pub use modules::agent::acceptance::provider_policy::Policy as NativeAcceptancePolicy;
pub use modules::agent::acceptance::staged_evidence::StageContract;
pub use modules::agent::acceptance::supervisor::{
    NativeSupervisor, Plan as NativeHostPlan, ProviderConsent,
};
