# Kế hoạch execution tools cho chat agent

Ngày: 2026-12-19. Trạng thái: **PLAN — chưa code**.

## 1. Mục tiêu

Cung cấp cho agent các tool chuyên biệt để kiểm tra và nghiệm thu code trong
project mà không mở shell tổng quát. Agent có thể chạy các lệnh Cargo/Git hợp lệ
qua tool của ForgeRust; host vẫn giữ quyền kiểm soát project, cwd, môi trường,
timeout, output và cancellation.

Không expose `shell`, `bash`, `sh`, `command`, hoặc tool nhận chuỗi lệnh tùy ý.
Không cho agent truyền root, project override, credential, biến môi trường tùy ý
hoặc executable path tùy ý.

## 2. Catalog tool đề xuất

### Tool `cargo`

Tool ID là `cargo`; `action` là enum bounded:

- `fmt` với `check=true` → `cargo fmt --all --check`.
- `check` với target `lib|bin|bins|all-targets`.
- `test` với filter/target bounded và `test_threads=1` mặc định.
- `build` với target `lib|bin|bins|all-targets`.
- `clippy` chỉ khi policy project cho phép; không mặc định bật `-D warnings` nếu repository chưa yêu cầu.

### Tool `git`

Tool ID là `git`; `action` là enum `status|diff|log|branch|show|commit|push`:

- `status`, `diff`, `log`, `branch`, `show` là read-only bounded actions.
- `commit` tạo commit qua argv cố định, cần plan/authorization, receipt diff,
  message bounded và idempotency key; không nhận `--no-verify`, hook bypass hoặc flag tùy ý.
- `push` đẩy branch/remote đã allowlist, cần explicit owner authorization,
  expected HEAD SHA và confirmation trước khi thực thi.

`commit` và `push` là tool thật trong registry với capability host-write riêng;
chúng không phải shell và không tự cấp approval.

Mỗi tool trả `display_command` chuẩn hóa từ tool/action/params, project/cwd,
exit code, status (`passed`, `failed`, `timeout`, `cancelled`, `unconfirmed`),
elapsed, stdout/stderr bounded, bytes, dòng bị truncate và request/operation ID.

## 3. Boundary bắt buộc

### Project/cwd

- Server lấy `project_id` từ session binding đã xác thực.
- Cwd luôn là project root do `ProjectRepository`/FileService trả về; agent không
  truyền root hoặc cwd.
- Chặn path vượt root, symlink escape, workspace metadata, `.env`, secret store
  và log credentials khi làm input/path.
- Mọi file read/diff đều đi qua FileService hoặc execution workspace boundary.

### Allowlist command

Mỗi tool có enum input riêng; server tự dựng argv cố định. Không chạy qua shell,
không nối chuỗi, không glob shell, không command substitution, không redirect.

Ví dụ server tự tạo:

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --test chat_sessions_cli -- --test-threads=1
 git status --short
```

Chuỗi hiển thị chỉ để audit; execution dùng argv tách phần tử.

### Resource bounds

- Timeout riêng theo tool, mặc định 5 phút cho một invocation.
- Giới hạn stdout/stderr theo bytes và dòng; khi vượt giới hạn trả
  `output_truncated=true`.
- Giới hạn số process đồng thời theo project/session.
- Không retry tự động command có side effect.
- `cargo_test` không được tự chạy toàn bộ workspace nếu agent không chọn target
  `all-targets` và policy cho phép.
- Hủy bằng ESC/Ctrl+C hoặc cancel API phải gắn đúng invocation ID.
- Khi process đã dừng nhưng chưa có exit evidence, trả `UNCONFIRMED`, không báo
  PASS.

### Environment

- Environment được server dựng từ allowlist cố định.
- Không nhận `env`, `PATH`, `DATABASE_URL`, API key hoặc secret từ model.
- Có thể đặt `CARGO_TERM_COLOR=never`, locale ổn định và project-specific config
  đã được deployment cho phép.
- Không truyền token provider vào subprocess.

## 4. Tool result contract

Mỗi execution result có dạng logic:

```json
{
  "tool": "cargo",
  "action": "test",
  "status": "failed",
  "project_id": 10,
  "cwd": ".",
  "argv": ["cargo", "test", "--test", "chat_sessions_cli", "--", "--test-threads=1"],
  "exit_code": 101,
  "elapsed_ms": 12840,
  "stdout": "... bounded ...",
  "stderr": "... bounded ...",
  "output_truncated": false,
  "request_id": "...",
  "invocation_id": "..."
}
```

Timeline lưu call/result theo `tool_call_id`; renderer hiển thị:

```text
⠋ Đang chạy test Cargo
  cargo · test · chat_sessions_cli · project 10

✗ Cargo test thất bại
  cargo · test · exit 101 · 12.8s
  └ stderr · 3 errors · output bounded
```

Không đổ toàn bộ stdout vào timeline. Agent nhận stdout/stderr bounded để phân
tích; output đầy đủ chỉ lưu reference qua FileService nếu policy cho phép.

## 5. Bước 8 — plan và authorization

- Intent detector nhận diện các yêu cầu `build`, `check`, `test`, `fmt`, `diff`,
  `status`, `log`.
- Agent phải trình bày plan trước khi chạy chuỗi execution dài.
- Plan lưu tool name, target, project, timeout class, output bound và plan version.
- `direct-authorized`: `cargo` action `fmt/check/test/build` và `git` action
  `status/diff/log/branch/show` có thể chạy theo policy đã
  cấp; ghi capability grant/audit, không hỏi approval giả mỗi tool.
- `approval-required`: từng plan execution cần owner approval một lần cho
  `plan_version`; tool call chỉ được chạy nếu plan/session/project/profile
  binding còn khớp.
- `git` action `commit` và `push` là host-write: cần capability grant, plan version,
  expected HEAD/diff guard và audit; `push` cần explicit owner authorization.
- Đổi project/profile, sửa plan hoặc thay target làm approval cũ stale.
- Plan bị dừng thì không nhận execution result mới ngoài invocation đang cleanup.

## 6. Bước 9 — cancel/reconnect/cleanup

- Mỗi process có `invocation_id` riêng.
- ESC/Ctrl+C/cancel API chỉ dừng invocation tương ứng.
- Disconnect chat không tự cancel process; reconnect đọc execution events từ
  cursor, không chạy lại Cargo/Git.
- Shutdown đóng admission, drain process đã cấp, reconcile process state sau
  restart.
- Duplicate cancel idempotent; cleanup timeout ghi `UNCONFIRMED`.
- Không retry `cargo test`, `cargo build`, `git_commit` hoặc `git_push` tự động.

## 7. Bước 10 — triển khai theo thứ tự

1. Chốt `ExecutionRequest`, `ExecutionResult`, status/error codes và timeline
   event schema.
2. Tạo service thực thi argv allowlist với cwd project binding, timeout,
   cancellation và output capture bounded.
3. Đăng ký catalog cargo/git read-only trong MCP registry, parser, timeline và
   usage guides.
4. Thêm route/API/CLI adapter dùng chung execution service; không tạo SQL hoặc
   filesystem adapter riêng.
5. Nối plan/approval state của Bước 8.
6. Nối progress/SSE/polling renderer của Bước 4; hiển thị command summary và
   kết quả bounded.
7. Thêm host-only `git_commit`/`git_push` sau khi read-only matrix ổn định.
8. Chạy fixture project dưới `.forgerust/tmp`, không dùng production database.
9. Chạy targeted test, PTY/API, cancel/reconnect, rồi full regression/Remote CI.

## 8. File dự kiến

- `src/modules/tools/execution.rs`: argv allowlist, cwd, timeout, output, cancel.
- `src/modules/tools/cargo_tools.rs`: Cargo request/response và handlers.
- `src/modules/tools/git_tools.rs`: Git read-only handlers.
- `src/modules/mcp/chat_capabilities.rs`: catalog capability execution.
- `src/modules/mcp/server.rs`/`registry.rs`: schema, admission, dispatch.
- `src/modules/chat_sessions/timeline.rs`/`events.rs`: execution call/result.
- `src/modules/tools/tool-usage/cargo_*.md`, `git_*.md`.
- `tests/execution_tools.rs`: disposable production-path tests.
- `tests/support/execution_pty.py`: PTY output/cancel/reconnect.
- `docs/chat-lifecycle/mcp/execution-tools-rp.md`: evidence sau khi code.

## 9. Acceptance

Chỉ đánh dấu execution tools hoàn tất khi có evidence:

- agent chỉ thấy tool đã đăng ký, không thấy shell;
- project/cwd isolation và env redaction PASS;
- Cargo/Git request hợp lệ chạy đúng argv;
- command sai schema bị từ chối trước process spawn;
- timeout/cancel/disconnect/reconnect có trạng thái chính xác;
- output bounded và không lộ secret;
- timeline/SSE/polling giữ đúng thứ tự call/result;
- PTY/API targeted tests và full regression được báo cáo riêng.

## 10. Exact argv contract

Các option hiển thị dưới đây là command thật mà execution service spawn bằng
argv tách phần tử. Server không rút gọn hoặc thay thế option khi chạy:

```text
cargo fmt --all --check
cargo check --bin forgerust
cargo check --all-targets
cargo test --test chat_sessions_cli -- --test-threads=1
cargo build --bin forgerust
cargo clippy --all-targets --all-features

git status --short
git diff -- src/cli/commands/chat_session.rs
git log -5 --oneline
git show --stat --oneline <validated-revision>
git commit -m <bounded-message>
git push origin <allowlisted-branch>
```

Mapping từ input tool:

- `cargo {"action":"fmt","check":true}` → `cargo fmt --all --check`.
- `cargo {"action":"check","bin":"forgerust"}` → `cargo check --bin forgerust`.
- `cargo {"action":"check","target":"all-targets"}` → `cargo check --all-targets`.
- `cargo {"action":"test","test":"chat_sessions_cli","test_threads":1}`
  → `cargo test --test chat_sessions_cli -- --test-threads=1`.
- `cargo {"action":"build","bin":"forgerust"}` → `cargo build --bin forgerust`.
- `cargo {"action":"clippy","all_targets":true,"all_features":true}`
  → `cargo clippy --all-targets --all-features`.
- `git {"action":"status","short":true}` → `git status --short`.
- `git {"action":"diff","path":"..."}` → `git diff -- <validated-path>`.
- `git {"action":"log","limit":5}` → `git log -5 --oneline`.

Mọi flag không nằm trong mapping đều bị từ chối trước khi spawn. `--all`,
`--check`, `--bin`, `--test`, `--test-threads`, `--all-targets` và các option
khác chỉ xuất hiện khi input enum/boolean tương ứng được policy cho phép. Audit
lưu cả `tool`, `action`, input chuẩn hóa và `argv` thực tế.
