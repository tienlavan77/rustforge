# Cargo/Git execution tools — Báo cáo

Ngày: 2026-12-19. Trạng thái: **PARTIAL — implementation có targeted tests; live chưa nghiệm thu**.

## Trạng thái trước cập nhật

Đây là báo cáo mới. Kế hoạch execution-tools-plan.md yêu cầu hai tool `cargo` và
`git`, action parameters, argv thực tế, usage guides, đăng ký timeline và kết quả
lỗi có hướng dẫn. Trước lượt này catalog chưa có execution tools.

## Triển khai

- Thêm execution service tại `src/modules/tools/execution.rs`.
- Tool `cargo`: fmt/check/test/build/clippy; dựng argv tách phần tử, không shell.
  `fmt check=true` mặc định chạy `cargo fmt --all --check`; bin/test/filter,
  target, all_features và test_threads được map vào argv.
- Tool `git`: status/diff/log/branch/show/commit/push. Commit chỉ dùng index đã
  stage. Push thường tới origin; không force/delete. Commit/push yêu cầu HEAD
  40 hex khớp; kết quả read Git trả HEAD để agent có thể sử dụng.
- Project active và root canonical qua FileService; Git từ chối repo tổ tiên
  khác project root. Cwd/project override và env model không được nhận.
- Env subprocess có allowlist, không truyền biến credential provider. Process
  stdin đóng; output pipe được drain và giữ tối đa 64 KiB mỗi stream.
- Timeout process 295 giây, kill_on_drop; khi timeout trả trạng thái timeout.
- Registry handler/schema, persistence policy, catalog chat và timeline dùng
  chung capability Execution. Không đưa execution vào tập read-only.
- Result có display_command, argv, exit_code, elapsed, stdout/stderr/truncation.
  Exit khác 0 được đánh dấu isError để agent phân tích.
- Lỗi tham số có usage_ref và yêu cầu đọc guide trước khi retry; protocol schema
  error cũng có error.data.usage_ref. Chat adapter giữ cơ chế lỗi có hướng dẫn.
- Hướng dẫn: src/modules/tools/tool-usage/cargo.md và git.md.
- CLI activity hiển thị tên action/target; SSE projection whitelist metadata
  không gửi output process vào progress.

## Validation

- Execution tests: **2 passed, 0 failed, 0 ignored**: exact argv, unsupported
  parameters/option injection và drain output bounded.
- Chat capability test: **1 passed, 0 failed, 0 ignored**.
- Timeline contract roundtrip bao gồm execution tools: **1 passed, 0 failed,
  0 ignored**.
- Build server/CLI PASS; format/diff checks PASS. Không chạy full suite.
- Live MCP smoke không kết nối được localhost:3300 (URLError); không claim live
  Cargo/Git PASS và không chạy commit/push trên repo của owner.

## Giới hạn còn lại

- Plan-version approval/diff receipt/idempotency bền vững chưa triển khai;
  quyền hiện tại theo Admin/project registry policy. expected_head không thay
  thế cho toàn bộ các guard đó.
- Cargo chạy build scripts/tests, Git chạy hooks/config của deployment dưới OS
  user server; đây không phải OS sandbox. Không claim filesystem isolation của
  subprocess bằng việc chỉ bind cwd.
- Chưa có bằng chứng process-tree termination, cancel/restart recovery hoặc
  timeout cleanup toàn bộ descendants. kill_on_drop không chứng minh các gate này.
- Output không tự đọc secret environment của provider, nhưng output do code/test
  trong project tự in có thể chứa dữ liệu project; chưa có content redaction
  tổng quát cho mọi kiểu secret.
- Chưa có live integration/PTY/Remote CI. Khi bật server mới, mở session chat mới
  để nhận catalog snapshot mới rồi nghiệm thu riêng.

## Cập nhật timeout cargo all-targets — 2026-12-19

- `cargo` action `test` với `target=all-targets` nay có process timeout **30 phút**.
- MCP chat tool-call wrapper cho cùng action chờ **31 phút**, để gateway không kết thúc round trước khi execution tool trả kết quả.
- Các action/tool round khác vẫn giữ timeout bounded hiện tại; không thêm giới hạn tổng phase.
- Timeout vẫn là một invocation riêng: khi hết hạn process bị kill/cleanup và trả `timeout`; session có thể tiếp tục bằng invocation mới.
- Build server/CLI và cài CLI đã PASS. Chưa chạy lại full all-targets thực tế trong lượt này.

## Continuation envelope sau restart — 2026-12-19

Đọc trạng thái báo cáo trước: execution tools vẫn **PARTIAL**; các giới hạn
live, process-tree cleanup và restart recovery chưa có evidence. Phần cập nhật
này chỉ bổ sung persistence cho provider round, không nâng acceptance thành
COMPLETED.

- Thêm `src/modules/chat_sessions/continuation.rs` với envelope bounded được
  lưu cạnh transcript qua FileService tại
  `.forgerust/messages/session-<id>.continuation.json`.
- Trước mỗi provider round ghi intent `dispatching`, request/round, checksum
  history và danh sách tool đã hoàn tất.
- Sau provider response ghi `response_received` cùng checksum response; không
  lưu credential, header hoặc raw body không bounded.
- Sau mỗi tool result ghi `tool_result_saved` và danh sách tool call đã hoàn tất.
- Envelope dùng CAS qua FileService, giới hạn 2 MiB và project/session path
  generated; thay đổi sidecar ngoài boundary bị từ chối.

Validation mới:

- `cargo fmt --all --check`: PASS.
- `cargo check --lib`: PASS.
- `modules::chat_sessions::continuation::tests::digest_is_stable_and_path_is_confined`:
  **1 passed, 0 failed**.

Giới hạn chính xác: envelope hiện đã được ghi để làm evidence và nền tảng
recovery, nhưng server **chưa tự động resume provider sau restart**. Recovery
hiện tại vẫn fail closed với lượt pending để không retry side effect. Cần một
revision tiếp theo để đọc envelope hợp lệ và resume chỉ các round không có
tool side effect chưa xác nhận.

## Continuation JSONL và provider adapter metadata — 2026-12-19

Đối chiếu trạng thái trước: continuation mới chỉ là sidecar JSON đơn ghi đè;
chưa giữ lịch sử nhiều round và chưa có metadata wire đủ cho từng provider.

- Đổi sidecar thành append-only:
  `.forgerust/messages/session-<id>.continuation.jsonl`.
- Mỗi transition được ghi qua `FileService` với CAS và giữ trong giới hạn 2 MiB;
  một envelope riêng không vượt quá 256 KiB.
- Envelope chung có `provider`, request/round/state, history/response checksum,
  danh sách tool đã hoàn tất, provider message ID và projection bounded của
  assistant blocks/output.
- Anthropic giữ projection `content` (bao gồm tool-use block cần cho wire);
  OpenAI/Codex giữ projection `output` và response ID. Không lưu auth header,
  API key hoặc raw body không giới hạn.
- Các mốc vẫn theo thứ tự: `dispatching` trước provider, `response_received`
  sau provider, `tool_result_saved` sau tool result. JSONL giữ toàn bộ round,
  không ghi đè round cũ.

Validation:

- `cargo fmt --all --check`: PASS.
- `cargo check --lib`: PASS.
- Continuation targeted test: **1 passed, 0 failed**.

Giới hạn chưa đổi: startup chưa tự resume provider. JSONL hiện cung cấp đủ
evidence/metadata để xây adapter resume, nhưng cần bước tiếp theo kiểm tra
provider state, loại các side effect đã hoàn tất và chỉ gửi round kế tiếp.

## Auto-resume implementation attempt — 2026-12-19

Đọc lại trạng thái trước: JSONL continuation đã có nhưng startup chưa resume.
Lần này đã nối production path ở `ChatSessionService` và startup:

- startup quét session `open` có lượt pending và gọi recovery dưới advisory lock;
- recovery đọc continuation JSONL, kiểm tra request/provider/profile version,
  catalog checksum, history checksum, complete tool-call/tool-result pairs và
  workspace không còn mở;
- chỉ gửi provider round kế tiếp từ history đã lưu; các tool call cũ được đưa vào
  `seen` và không dispatch lại;
- thiếu envelope, checksum sai, profile/catalog đổi, workspace còn mở hoặc tool
  result chưa đủ thì giữ `UNCONFIRMED`/fail closed;
- thêm migration `20261219000100_chat_continuations` làm anchor checksum scoped
  theo session/owner/project;
- thêm test matrix Anthropic/OpenAI cho binding, thiếu result, workspace mở và
  checksum sai.

Validation:

- `cargo fmt --all`: PASS.
- `cargo check --lib`: PASS.
- Full disposable `session_database_flow` sau khi nối auto-resume: **FAIL** ở
  `timeline_page` với `SESSION_BUSY`; log cho thấy provider fixture đã hoàn tất
  các round nhưng recovery giữ advisory lock trong đường gọi lồng. Đây là lỗi
  integration cần sửa trước khi claim resume PASS.

Kết luận: auto-resume đã được nối vào startup/recovery nhưng **chưa nghiệm thu
hoàn tất**. Không đánh dấu restart/resume PASS cho tới khi loại bỏ deadlock
`SESSION_BUSY` và chạy lại disposable crash/restart test thành công.
