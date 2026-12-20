//! Internal Anthropic transport, correlated turns and host-authorized ForgeRust MCP bridge.
//! Transport Anthropic nội bộ, turn đúng correlation và MCP bridge ForgeRust được host cấp quyền.

// N5 exposes only the explicit native CLI route; ACP never selects these modules.
// N5 chỉ mở route CLI native tường minh; ACP không chọn các module này.
#[allow(dead_code)]
pub(crate) mod anthropic;
#[allow(dead_code)]
pub(crate) mod bridge;
#[allow(dead_code)]
pub(crate) mod contract;

pub mod acceptance;
pub(crate) mod observer;
#[allow(dead_code)]
pub(crate) mod orchestrator;
pub(crate) mod provenance;
pub(crate) mod readiness;

#[cfg(test)]
mod tests;
