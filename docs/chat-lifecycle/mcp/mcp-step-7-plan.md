# Bước 7 — Tích hợp tool chỉnh sửa file vào chat

Ngày: 2026-12-19. Trạng thái: **PLAN — chưa triển khai theo tài liệu này**.

## 1. Mục tiêu và phạm vi

Cho agent làm việc trong cùng chat session: đọc code → stage chỉnh sửa → đọc lại overlay → xem diff → commit/discard theo quyền server → trả lời. Giữ luồng ChatTransport Anthropic/OpenAI đang chạy; không chuyển sang route invoke/runtime native cũ.

Tái sử dụng implementation có sẵn, không viết lại engine sửa file. Commit ở đây là lưu thay đổi từ overlay xuống filesystem, **không phải git commit/push**. Chạy shell, build/test tự động chưa thuộc bước này. UX plan/approval đầy đủ thuộc Bước 8.

## 2. Hiện trạng source và phần cần nối

- `src/modules/tools/edit_overlay.rs`: có begin, checked_snapshot, write_file, delete_file, edit_file, apply_patch, diff, status, discard, commit_expected.
- `src/modules/files/workspace_transaction.rs`: transaction/receipt qua FileService; cần khảo sát recovery contract thực tế trước khi nối persistence mới.
- `src/modules/tools/edit_commit.rs`: hậu xử lý receipt, invalidation/enqueue index jobs. Không coi enqueue là index/publication hoàn tất.
- `src/modules/mcp/server.rs`: descriptor/handler chỉnh sửa đã có, agent reader admission và workspace accessor đã có; phải chọn capability cho chat thay vì mở toàn bộ registry.
- `src/modules/mcp/agent_edits.rs`: đã có host review/approval/commit/discard; tái sử dụng boundary phù hợp, không mang nguyên ACP subprocess runtime vào chat.
- `src/modules/mcp/chat_session.rs`: hiện chỉ bảy tool đọc, adapter được tạo trong mỗi tool turn. Không mở mutation trước khi có ownership/lifecycle workspace theo chat session.
- `src/modules/agent_profiles/chat_tools.rs`, `chat_transport.rs`: parser/provider schema chỉ mở bảy tool đọc.
- `src/modules/chat_sessions/timeline.rs`: validator tên tool đang có danh sách riêng; lỗi thiếu skills vừa qua cho thấy cần contract test chống lệch khi thêm tool.

## 3. Tool/capability contract

| Tool/action | Bên gọi | Hành vi |
| --- | --- | --- |
| Bảy tool đọc Bước 6 | Agent | Giữ nguyên, readback nhận đúng workspace hiện hành nếu tool hỗ trợ overlay. |
| `edit_begin` | Agent có quyền stage | Tạo hoặc trả workspace active đúng chat session; không tạo workspace vô hạn khi gọi lại. |
| `edit_status` | Agent | Trạng thái, generation và danh sách path bounded; không tự cấp quyền. |
| `edit_file` | Agent có quyền stage | Replace bounded, kiểm tra base checksum và số match; chỉ thay overlay. |
| `write_file` | Agent có quyền stage | Tạo/thay nội dung bounded trong overlay; không ghi trực tiếp xuống source. |
| `delete_file` | Agent có quyền stage | Stage xóa, chưa xóa source trên đĩa. |
| `apply_patch` | Agent có quyền stage | Parse/validate patch, stage nguyên tử theo contract engine hiện có. |
| `edit_diff` | Agent/owner | Diff bounded từ workspace generation cụ thể. |
| `edit_discard` | Agent nếu policy cho phép hoặc owner | Hủy staged changes của đúng workspace; giữ disk nguyên trạng. |
| Commit workspace | Owner/host controller | Kiểm tra review fingerprint/generation/base checksums rồi commit qua FileService transaction. Không đưa `edit_commit` vào catalog agent mặc định. |

Policy server quyết định `read`, `stage`, `discard`, `commit`: actor/project/profile/session binding không do model truyền vào. Direct-authorized không hỏi approval mỗi lần stage. Nếu policy yêu cầu approval thì thiếu grant trả lỗi rõ ràng; không tự giả lập approval. Theo kế hoạch hiện tại, commit có thao tác review/xác nhận riêng của owner. Không thêm prompt approval mặc định cho từng tool.

## 4. Triển khai theo thứ tự

### 7.1 — Contract và đăng ký tool đồng bộ

- Thêm `src/modules/mcp/chat_capabilities.rs`: định nghĩa tập tên/schema capability chat dùng chung, phân biệt read/stage/host action. Registry vẫn là authority cấp quyền thực thi.
- Sửa `mcp/chat_session.rs`, `mcp/server.rs`, `agent_profiles/chat_tools.rs`, `chat_sessions/service/tool_turn.rs` để dùng contract chung khi chọn catalog, parse và dispatch.
- **Bắt buộc cập nhật validator timeline trước khi bật tool:** đăng ký `edit_begin`, `edit_status`, `edit_file`, `write_file`, `delete_file`, `apply_patch`, `edit_diff`, `edit_discard` cùng các host action được ghi nhận. Kiểm tra `edit_commit`/`edit_discard` đang thiếu trong danh sách cũ và chọn representation host rõ ràng.
- Tách khả năng ghi nhận event với quyền chạy tool: timeline kiểm tra tên bounded/hợp lệ, schema/correlation/order; registry kiểm tra quyền. Không dùng timeline như lớp cấp quyền thứ hai. Nếu giữ danh sách tên cho schema version thì lấy từ contract chung, không chép tay danh sách mới.
- Test tự động mọi tool trong catalog encode/decode được timeline; parser hai provider nhận đúng tên; unknown/mutation ngoài grant bị từ chối ở admission, không phát sinh TIMELINE_CONFLICT giả.
- Không cho invalid arguments hoặc capability denial làm hỏng timeline: trả tool result `is_error=true` và usage reference cho agent khi có thể tiếp tục.

### 7.2 — Workspace ownership và persistence

- Thêm `src/modules/chat_sessions/service/edit_workspace.rs`: controller workspace scoped owner + project + session + profile version; workspace ID do host sinh.
- Sửa `service.rs`, `live.rs` và `mcp/chat_session.rs`: giữ/rebind workspace giữa nhiều turn; mutex/lease theo session, không singleton dùng chung project.
- Thêm `src/modules/files/chat_workspace.rs` nếu engine hiện tại chưa có lưu overlay durable: lưu snapshot/manifest qua FileService dưới `.forgerust/messages/session-<id>/workspace/`, không để CLI/handler ghi filesystem trực tiếp.
- Manifest phải có schema version, ownership, generation, paths/checksums và state; cập nhật atomic, recovery chỉ nhận snapshot hợp lệ. Không persist credential/provider state.
- Reopen lấy đúng workspace, không gọi lại tool để dựng lại. Crash khi stage không tự commit; crash khi commit reconcile bằng transaction receipt, không retry side effect mù.
- Nếu cần metadata DB: thêm migration up/down theo timestamp chưa dùng, repository scoped và migration verification; không sửa checksum migration đã chạy.

### 7.3 — Nối tool chỉnh sửa production

- Sửa `mcp/chat_session.rs`, `mcp/server.rs`: capability snapshot của chat có tool stage được phép; reuse handler `EditWorkspace`/FileService đang có.
- `file_read` thấy bản staged; deleted trả lỗi có nghĩa; `code_grep` chỉ nhận overlay đúng session. Code search/read giữ contract index: code staged chưa index không được báo current index giả, hướng agent dùng file_read khi thích hợp.
- Chặn sửa `.env`/credential, log, timeline/workspace metadata và các path dành riêng theo FileService/path policy hiện có. Không dùng tên file từ model để chọn root/workspace hoặc ghi đè host evidence.
- Sau stage trả `staged_success`, workspace generation, checksum, summary bounded; không tuyên bố disk đã đổi.
- Commit/discard đóng quyền trên generation cũ; tool tiếp theo phải kiểm tra workspace state và grant hiện hành.
- Thêm usage guides tại `src/modules/tools/tool-usage/` cho các tool mới theo cùng contract lỗi đã có.

### 7.4 — Review/commit/discard qua API và CLI

- Thêm `src/modules/chat_sessions/edits.rs` cho DTO bounded và `edit_handler.rs` cho handler nếu tách file giúp tránh handler hiện tại quá lớn.
- Nối route scoped cùng auth/project/session boundary hiện có:
  - `GET /api/admin/chat/sessions/{id}/edits?project_id=...`: status/diff bounded, review fingerprint/generation.
  - `POST /api/admin/chat/sessions/{id}/edits/commit`: project, request ID idempotency, workspace ID, expected generation và review fingerprint.
  - `POST /api/admin/chat/sessions/{id}/edits/discard`: project, request ID, workspace/generation.
- Server kiểm tra owner/current binding/policy, không tin token actor hoặc approval claim trong payload model.
- CLI dự kiến: `::edit status`, `::edit diff [path]`, `::edit commit`, `::edit discard`. CLI lấy binding hiện tại; không cho command lén đổi project/profile. Commit dùng review server vừa trả, từ chối stale generation.
- Lặp request commit trả receipt cũ hoặc trạng thái rõ ràng, không commit lại. Sau disk commit mà index enqueue lỗi phải báo committed + post-processing pending; không trả generic failed khiến người dùng retry mutation.

### 7.5 — Timeline, renderer và log

- Sửa `timeline.rs`, `service/timeline_store.rs`, `events.rs`, `service/tool_turn.rs`: persist tool call trước effect, result sau effect; host commit/discard có event typed riêng hoặc representation host rõ ràng, không giả mạo model call.
- Result lớn dùng reference/checksum trong session results theo contract hiện có; diff/content không đổ toàn bộ lên progress.
- CLI `chat_session.rs`, `chat_session/output.rs`, `chat_session/tui.rs`: render tên tool, path bounded, stage/diff/commit/discard status; không thay luồng nhập đang ổn định.
- Reopen giữ đúng thứ tự user → call/result → review/host action → assistant; không replay tool/provider. Commit xuống disk khác với git commit phải thể hiện rõ trong text.
- Log qua service hiện có: session/request/operation/workspace ID, generation, stage, elapsed, error code; không log raw file content/secret. Phân biệt tool failure, persistence failure, commit conflict và post-processing pending.

### 7.6 — Kiểm thử và nghiệm thu

- Unit: contract catalog/parser/timeline/usage-ref đủ mọi tool, tên lạ, bounds, patch/replace failure, secret/path denial.
- Integration production trên project và MariaDB schema disposable trong `.forgerust/tmp`: stage → overlay read/diff → owner commit; disk nguyên trạng trước commit; receipt/index enqueue đúng sau commit.
- Matrix tạo/sửa/xóa/patch/discard, checksum hoặc diff generation stale, hai session cùng project, cross-project/owner denial, duplicate request, profile disabled/changed giữa các effect.
- Restart/crash: manifest stage khôi phục đúng; incomplete commit có receipt/reconciliation, không tự replay; giới hạn output và result reference nguyên vẹn.
- PTY/API: lệnh ::edit, diff/review, ESC/Ctrl+C, quit/reopen; duplicate progress không render hai lần; hai provider giữ tool call ID.
- Chạy targeted theo boundary, không full project mặc định. Các lệnh dự kiến sau khi tạo test:
  - `cargo fmt --all --check`
  - `cargo check --lib --bins`
  - `cargo test --lib modules::chat_sessions::timeline::tests -- --test-threads=1`
  - `cargo test --lib modules::agent_profiles::chat_tools -- --test-threads=1`
  - `cargo test --lib modules::mcp::server::tests -- --test-threads=1`
  - `cargo test --test chat_session_edits -- --test-threads=1`
  - `cargo test --test chat_sessions_cli -- --test-threads=1`
- Harness chuẩn bị fixture và lưu bằng chứng qua FileService; agent không được tự quyết định PASS. Không seed/delete dữ liệu database nghiệp vụ.

## 5. File mới dự kiến

| File | Trách nhiệm |
| --- | --- |
| `src/modules/mcp/chat_capabilities.rs` | Contract chung tên/capability chat. |
| `src/modules/chat_sessions/service/edit_workspace.rs` | Ownership, lifecycle, review/commit/discard controller. |
| `src/modules/chat_sessions/edits.rs` | DTO status/review/commit và response. |
| `src/modules/chat_sessions/edit_handler.rs` | API adapter owner scoped. |
| `src/modules/files/chat_workspace.rs` | Durable snapshot qua FileService nếu chưa có abstraction tái sử dụng. |
| `src/modules/tools/tool-usage/<tool>.md` | Hướng dẫn input/output/error của từng tool bổ sung. |
| `tests/chat_session_edits.rs` | Disposable integration/HTTP/recovery fixtures. |
| `tests/support/chat_edit_pty.py` | PTY stage/review/commit/discard/reopen. |
| `docs/chat-lifecycle/mcp/mcp-step-7-rp.md` | Báo cáo triển khai/evidence, tạo sau khi code. |

## 6. Acceptance

Bước 7 chỉ đạt targeted/local khi: đăng ký tool đồng bộ tất cả tầng; timeline không từ chối tên tool hợp lệ; stage/readback/diff/commit/discard chạy cùng session; commit guarded/idempotent; crash/reopen không replay; isolation, stale evidence và targeted integration/PTY PASS.

Live owner, offline tests, disposable integration và Remote CI ghi riêng. Chưa đủ evidence thì ghi PARTIAL chính xác. Bước 6 còn các ca nghiệm thu tạm hoãn riêng trong mcp-step-6-rp.md; không tuyên bố Bước 7 tự hoàn tất chúng.
