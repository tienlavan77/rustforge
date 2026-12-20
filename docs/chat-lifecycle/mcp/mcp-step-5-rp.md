# Bước 5 — Báo cáo triển khai `code_search` và `code_read`

Ngày: 2026-12-18.

## Tóm tắt

Đã triển khai lớp read-only đầu tiên theo kế hoạch Bước 5. Chat không còn hard-code chỉ `file_read`; catalog và wire parser hiện nhận thêm `code_search` và `code_read`. CLI project đã có lệnh đọc symbol indexed dùng cùng Code Index/FileService/CodeCache production path.

## Đã code

- `src/modules/mcp/chat_session.rs`
  - Chat MCP allowlist chính xác `file_read`, `code_search`, `code_read`.
  - Schema lấy từ trusted registry sau initialize/tools-list.
  - Thêm generic `call` giữ project context server-side; helper `read` cũ vẫn tương thích.
- `src/modules/agent_profiles/chat_tools.rs`
  - Parser Anthropic/OpenAI giữ `name`, call ID và arguments cho ba read-only tools.
  - Tool ngoài allowlist vẫn bị từ chối.
- `src/modules/agent_profiles/chat_transport.rs`
  - Anthropic nhận schema `input_schema` cho toàn bộ catalog.
  - OpenAI Responses nhận function tools tương ứng.
- `src/modules/chat_sessions/service/tool_turn.rs`
  - Dispatch theo tool name, persist call/result và summary bounded cho `file_read`, `code_search`, `code_read`.
  - Giữ admission/session/project/profile checks và continuation limits hiện có.
- `src/cli/command.rs`, `src/cli/commands/project.rs`
  - Thêm `forgerust project read --project-id ... --path ... --symbol ... [--expected-sha256 ...] [--json]`.
  - Lệnh dùng `read_indexed_symbol_with_cache`, FileService và checksum/index guard; không đọc file trực tiếp.

## Validation

- `cargo fmt --all`: PASS.
- `cargo check --bin forgerust`: PASS.
- `cargo test --lib modules::agent_profiles::chat_tools -- --test-threads=1`: PASS — 1 passed.
- `cargo test --lib modules::chat_sessions::timeline -- --test-threads=1`: PASS — 2 passed.
- `git diff --check`: PASS.

## Chưa hoàn tất

- Đã thêm API read-only `POST /api/admin/projects/{project_id}/code-search` và `code-read`, nhưng chưa có live MariaDB/HTTP integration evidence cho hai route.
- Production-path MariaDB/FileService code-read suite đã chạy: `cargo test --test code_read --no-fail-fast -- --test-threads=1` — **11 passed, 0 failed**; gồm stale snapshot, ambiguous symbol, checksum handoff và cross-project FileService isolation.
- Chưa có HTTP route integration test riêng cho hai API mới.
- PTY search/read fixture mới được thêm nhưng chưa PASS: runtime fixture hiển thị `code_search` và final assistant; `code_read` event chưa xuất hiện trong renderer progress, nên giữ **UNCONFIRMED** và cần điều tra event/progress projection tiếp.
- Chưa chạy provider live, full regression hoặc Remote CI.
- CLI search hiện tái sử dụng command project search có sẵn; chưa tách alias top-level `forgerust code-search` theo tài liệu thiết kế.

## Trạng thái

**PARTIAL — code path targeted.** Catalog/transport/dispatch, CLI indexed-read và API read-only parity đã compile và có contract evidence. Chưa đánh dấu Bước 5 hoàn tất cho tới khi disposable integration, HTTP scope/stale evidence và PTY evidence được triển khai.
