# MCP CLI Install Fix Report

Ngày: 2026-12-06

## Implementation

- `mcp client install/status/doctor/enable/disable/remove` giữ local project settings path và resolve project từ current directory khi không truyền selector.
- Client settings path dùng `.mcp.json` hoặc `.codex/config.toml` trong project đã registered.
- Local client workflow không đọc `FORGERUST_MCP_ADMIN_TOKEN` và không gọi admin HTTP.
- Admin token vẫn bắt buộc trong `mcp admin ...`; không hạ boundary admin.
- Unmanaged current directory bị reject trước write qua registered-root/project metadata validation.
- Project binding trong generated entry được lấy tự động từ project lookup; người dùng không cần nhập project ID cho workflow current-directory.
- Tool register/publish/enable/exposure không bị trộn vào install.

## Evidence

- Current-directory selector contract: PASS.
- No-admin-token install boundary: PASS targeted.
- Existing config merge/project scope: PASS inherited and targeted.
- Admin command token boundary: unchanged and still required.
- Actual vendor Claude/Codex smoke: NOT AVAILABLE / NOT RUN.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- `mcp_cli_install_current_project`: 2 passed, 0 failed
- `mcp_cli_config`: PASS
- `git diff --check`: PASS
- Full runtime evidence inherited: 238 passed, 0 failed, 2 ignored

## Status

```text
MCP CLI install / current project: PASS local
```

`mcp client install` is a project-local settings operation and does not require an MCP admin token. `mcp admin` remains a separate trusted control-plane operation requiring `FORGERUST_MCP_ADMIN_TOKEN`.
