# Bước 7 — Báo cáo triển khai tool chỉnh sửa file trong chat

Ngày: 2026-12-19. Trạng thái: **PARTIAL — contract/catalog và session workspace binding đã code; integration commit chưa nghiệm thu**.

## Tóm tắt kế hoạch trước triển khai

Bước 7 yêu cầu nối các tool chỉnh sửa đã có vào chat: stage trong overlay theo session/project, readback/diff/discard, commit qua FileService transaction với checksum/receipt, đồng bộ registry/parser/timeline và không mở subprocess. `edit_commit` là host action; không đưa quyền commit trực tiếp cho model mặc định. Timeline phải dùng contract chung để tránh tool được registry cho phép nhưng validator từ chối.

## Đã triển khai

- `src/modules/mcp/chat_session.rs`
  - Thêm catalog capability edit gồm `edit_begin`, `edit_status`, `edit_file`, `write_file`, `delete_file`, `apply_patch`, `edit_diff`, `edit_discard`.
  - Thêm `is_chat_tool` dùng chung cho read và staged-edit admission.
  - `ChatMcp` giữ session MCP/overlay theo `chat_session_id` qua nhiều lượt, thay vì tạo session mới mỗi tool turn.
  - Schema `tools/list` của chat yêu cầu toàn bộ bảy read-only và tám staged-edit tool.
  - `edit_commit` không nằm trong agent catalog; commit vẫn là host/controller boundary.
- `src/modules/chat_sessions/service.rs` và `service/tool_turn.rs`
  - Thêm map `chat_session_id -> Arc<Mutex<ChatMcp>>`, giữ workspace/session state qua continuation.
  - Giữ project binding, session advisory lock và profile admission hiện có.
- `src/modules/chat_sessions/timeline.rs`
  - Đăng ký tám tên staged-edit tool trong validator timeline cùng bảy read-only tool.
  - Timeline chỉ kiểm tra tên/correlation/schema/order; registry admission vẫn là authority cấp quyền.
- Thêm test capability contract để bảo đảm mọi tên catalog được admit và tên lạ/subprocess/host commit bị từ chối.
- Giữ toàn bộ mutation qua handler `EditWorkspace`/FileService production hiện có; không thêm SQL/filesystem adapter riêng cho chat.

## Kiểm thử đã chạy

- `cargo fmt --all --check`: PASS.
- `git diff --check`: PASS.
- `cargo check --lib`: PASS; warnings hiện hữu không chặn build.
- Timeline tests: **3 passed, 0 failed, 0 ignored**.
- MCP server tests: **12 passed, 0 failed, 283 filtered out**.
- Chat capability contract: **1 passed, 0 failed**.
- Code search/read sau chỉnh sửa xác nhận `run_tool` và test capability hiện hành qua MCP checksum.

## Giới hạn và việc còn lại

Chưa coi Bước 7 hoàn tất vì chưa có bằng chứng production integration cho:

- disposable project/MariaDB fixture: `edit_begin -> edit_file/write_file/delete_file/apply_patch -> file_read/diff -> discard`;
- owner review fingerprint, commit expected generation và `edit_commit` host route;
- disk không đổi trước commit, receipt/index enqueue sau commit, post-processing pending;
- stale checksum/generation, cross-session/cross-project isolation, duplicate request và profile thay đổi;
- crash/restart/reopen workspace recovery, không replay provider/tool;
- PTY/API renderer `::edit`, diff/discard/commit và ESC/Ctrl+C;
- full regression/Remote CI.

Live server cần restart để nạp binary/source mới trước khi thử stage edit. Không seed dữ liệu vào database nghiệp vụ; fixture phải nằm dưới `.forgerust/tmp` và schema disposable.

## Acceptance

**PARTIAL.** Contract đăng ký, timeline validation và session-bound workspace retention đã triển khai và có targeted PASS. Stage/diff/commit/discard production evidence, recovery/isolation và PTY/API acceptance chưa chạy nên chưa nâng lên COMPLETED.

## Cập nhật contract capability — 2026-12-19

- Tách contract canonical tại `src/modules/mcp/chat_capabilities.rs`; chat catalog và timeline validator không còn duy trì hai danh sách tên tool độc lập.
- Chat MCP dùng `agent_chat_session` để lấy snapshot policy-visible gồm read và staged-edit; host-only `edit_commit` vẫn ngoài catalog agent.
- Parser provider và `tool_turn` đều kiểm tra contract canonical; timeline test chạy cả read và edit names.
- ChatMcp được giữ theo session ID; session close/delete loại bỏ binding MCP trong RAM.
- Tool usage guides đã thêm cho tám staged-edit tool.

Validation bổ sung: `cargo check --lib` PASS; timeline all-tools roundtrip PASS; MCP server 12 tests PASS; capability contract PASS.

Phạm vi chưa đổi: chưa có API/CLI review-commit-discard route, durable overlay manifest, disposable stage→diff→commit integration, crash recovery hoặc PTY live evidence. Vì vậy acceptance vẫn **PARTIAL**.

## Cập nhật contract canonical và binary — 2026-12-19

- Thêm `src/modules/mcp/chat_capabilities.rs` làm nguồn tên tool duy nhất cho chat catalog, parser và timeline validator.
- `agent_chat_session` tạo snapshot theo policy project với read + staged-edit; workspace chỉ được tạo khi `edit_begin` chạy.
- Parser Anthropic/OpenAI nhận các tool đã đăng ký trong contract; `tool_turn` dùng cùng predicate, không còn allowlist read-only riêng.
- `ChatMcp` giữ theo session ID, giới hạn tối đa 1024 binding; close/delete loại binding khỏi RAM.
- Thêm usage guide cho tám staged-edit tools.
- Build/cài CLI: `forgerust 1.2.0`, binary `~/.local/bin/forgerust` đã cập nhật. CLI chưa có `::edit` command/API commit route; phần đó vẫn là việc còn lại.

Validation: provider mapping **1 passed**; MCP server **12 passed**; timeline all-tools roundtrip **1 passed**; capability contract **1 passed**; `cargo check --lib` và format PASS.

## Cập nhật CLI/API edit — 2026-12-19

- Thêm `POST /api/admin/chat/sessions/{id}/edits` với request `{name, arguments}`; handler xác thực JWT/Admin/project/session và chỉ cho tám staged-edit tool.
- Thêm `ChatSessionService::edit_tool`, đi qua MCP workspace đã giữ theo session ID; không nhận project/root/workspace từ agent.
- CLI chat hỗ trợ:
  - `::edit begin`
  - `::edit status`
  - `::edit diff [path]`
  - `::edit discard`
- Usage guides của tám tool đã được thêm dưới `src/modules/tools/tool-usage/`.
- Build/cài lại CLI thành công: `forgerust 1.2.0` tại `~/.local/bin/forgerust`.

Giới hạn: `::edit commit` và route commit host review chưa mở; disk commit vẫn bị chặn cho đến khi có review fingerprint/generation. Chưa có disposable integration/PTY evidence; acceptance tiếp tục **PARTIAL**.

## Phần còn tồn đọng sau live acceptance — 2026-12-19

### Tóm tắt trước cập nhật

Báo cáo đã xác nhận contract catalog/timeline, workspace giữ theo session, nhóm `::edit` begin/status/diff/discard và API staged-edit đã code. Targeted tests và live overlay test PASS có giới hạn; chưa có commit/recovery/isolation đầy đủ nên trạng thái vẫn PARTIAL.

### Evidence live mới

- Agent chạy `edit_begin -> file_read -> edit_file -> edit_status -> edit_diff -> file_read -> edit_discard`.
- Overlay hoạt động đúng; thay đổi không ghi vào disk trước commit.
- `edit_discard` khôi phục `README.md` về nội dung ban đầu.
- Expected checksum sai bị từ chối bằng `base_changed`.
- Không commit và không xóa file thật.
- Lượt nghiệm thu dài đã chạm lỗi `TOO_MANY_REQUESTS` do logic cũ giới hạn tám provider rounds; code đã bỏ giới hạn round cố định. Hiện mỗi provider/tool request có timeout 5 phút, còn tổng round không giới hạn cố định; history 8 MiB vẫn là bounded payload guard.
- Log trên đĩa tại `.forgerust/log/forgerust-server.log` ghi session/request/operation/tool input-output/error và thời gian chạy.

### Các phần còn tồn đọng cần xử lý

1. **Commit guarded:** thêm host review fingerprint/generation, `::edit commit` và API commit; kiểm tra checksum trước/sau, idempotent request và receipt. Không để agent tự dựng approval/commit capability.
2. **Post-commit evidence:** chứng minh receipt được enqueue đúng project, index job/publication pending được báo riêng, không biến post-processing lỗi thành rollback giả.
3. **Durable overlay/recovery:** lưu manifest workspace qua FileService; kiểm tra crash/restart/reopen, stale manifest và cleanup; không replay provider/tool.
4. **Isolation matrix:** hai session cùng project và hai project khác nhau không thấy hoặc sửa overlay của nhau; profile/project bị disable hoặc đổi version phải fail closed.
5. **Mutation matrix:** `write_file`, `delete_file`, `apply_patch`, nhiều file, path policy, file lớn, stale generation và duplicate request.
6. **PTY/API acceptance:** `::edit` status/diff/commit/discard, ESC/Ctrl+C, render progress một lần, reconnect và timeline thứ tự.
7. **Regression evidence:** targeted integration disposable trong `.forgerust/tmp`, sau đó full regression/Remote CI; không dùng live smoke hoặc targeted PASS để đóng toàn bộ gate.

### Acceptance hiện tại

**PARTIAL/PASS có giới hạn.** Overlay, discard, stale checksum và tool logging đã có evidence live. Commit, recovery, isolation, PTY/API và full regression còn thiếu; Bước 7 chưa được nâng thành COMPLETED.

## Cập nhật guarded commit — 2026-12-19

- `EditWorkspace::review_fingerprint` tạo review bounded gồm `workspace_id`, generation, fingerprint SHA-256 và diff; diff bị truncate thì review fail closed.
- Thêm API:
  - `POST /api/admin/chat/sessions/{id}/edits/review`
  - `POST /api/admin/chat/sessions/{id}/edits/commit` với `{generation,fingerprint}`
- `ChatSessionService::edit_review/edit_commit` giữ owner/project/session binding, kiểm tra lại fingerprint ngay trước commit, commit bằng `commit_expected`, rồi dispatch receipt/index post-processing. Fingerprint cũ hoặc generation cũ trả `Edit review is stale`; không ghi disk.
- CLI thêm `::edit review` và `::edit commit`. `::edit commit` lấy review hiện tại rồi gửi commit guarded; agent không tự nhận commit capability.
- Build/cài CLI PASS: `forgerust 1.2.0` tại `~/.local/bin/forgerust`.

Validation: `cargo check --bin forgerust` PASS, format/diff check PASS. Chưa chạy live commit disposable, crash recovery, isolation matrix hoặc Remote CI; acceptance vẫn **PARTIAL** cho tới khi có evidence các ca đó.

## Cập nhật đăng ký MCP guarded commit — 2026-12-19

- Đăng ký `edit_review` và `edit_commit` vào `EDIT_TOOLS`, registry handler, builtin schema, persistence policy và timeline validator.
- `edit_review` trả `workspace_id`, generation, fingerprint và diff bounded.
- `edit_commit` yêu cầu bắt buộc `generation` + `fingerprint`; server đối chiếu lại review ngay trước `commit_expected`. Sai/stale trả `edit_review_stale`, không ghi disk.
- Receipt commit được dispatch qua `edit_commit::dispatch`; post-processing pending trả riêng trong kết quả.
- Agent giờ có thể thấy và gọi hai tool này qua MCP; commit vẫn bị giới hạn bằng generation/fingerprint guard, không nhận approval giả từ payload.
- Build/cài CLI: `forgerust 1.2.0`; `cargo check --bin forgerust`, format và diff check PASS.

Cần restart ForgeRust server để nạp binary mới, sau đó chạy lại prompt commit guarded. Chưa có live commit receipt/recovery/isolation evidence nên acceptance vẫn **PARTIAL**.

## Cập nhật dispatch và live guarded-commit — 2026-12-19

### Tóm tắt trước cập nhật

Báo cáo trước đã có API/CLI review-commit và registry `edit_review`, nhưng live request vẫn trả `invalid_request`; vì vậy commit receipt chưa được nghiệm thu và Bước 7 còn PARTIAL.

### Sửa lỗi production

- Bổ sung `ToolHandler::EditReview` vào nhóm dispatch workspace của `run_tool_inner` trong `src/modules/mcp/server.rs`.
- Nguyên nhân: registry/schema đã nhận `edit_review`, nhưng điều kiện dispatch bỏ sót handler này nên request không đi tới `EditWorkspace::review_fingerprint`.
- Thêm usage guide `src/modules/tools/tool-usage/edit_review.md`, mô tả generation/fingerprint, diff bounded và lỗi stale.
- Server watch đã rebuild binary `target/debug/forgerust-server` và nạp registry mới trên cổng 3300.

### Validation

- `cargo fmt --all --check`: PASS.
- `cargo check --bin forgerust-server`: PASS; chỉ còn các warning hiện hữu.
- MCP server tests: **12 passed, 0 failed**.
- MCP `code_search -> code_read` sau sửa xác nhận `run_tool_inner` chứa `ToolHandler::EditReview` trong dispatch guard.

### Live evidence

1. Session `6adbd2d584d8`:
   - `edit_begin`: PASS.
   - `write_file(step7-live-check.txt)`: PASS, generation `1`.
   - `edit_review`: PASS, fingerprint `sha256:f1f20d59df652eb06fcd3f28ab190c6f5a0daf36fe72bb6e4ee87ca102473448`.
   - `edit_commit`: PASS; receipt ghi event `create`, checksum mới `sha256:9a450cebf48f5402795c714749aecf844fd1e99f1f5cfaea23263ca8290f76a4`, `post_processing_pending=false`.
   - Disk readback khớp nội dung đã commit.
2. Session `9e4daf8353ff`:
   - `edit_begin -> delete_file(step7-live-check.txt) -> edit_review -> edit_commit`: PASS.
   - Receipt ghi event `delete`, checksum cũ khớp checksum create.
   - Disk sau commit: file không còn tồn tại.
3. Stale guard:
   - Review generation/fingerprint cũ sau một mutation mới trả HTTP `409 CONFLICT` (`Edit review is stale`).
   - `edit_discard` sau đó dọn overlay; disk không chứa fixture stale.
4. Log runtime ghi các tool call, operation ID, project ID và output/error trong `.forgerust/log/forgerust-server.log`.

### Acceptance

Guarded commit, receipt, disk readback, delete recovery path và stale-generation rejection hiện đã có live evidence. Bước 7 vẫn **PARTIAL**, vì chưa có bằng chứng đầy đủ cho crash/restart recovery, cross-session/cross-project isolation, mutation matrix mở rộng, PTY renderer và full regression/Remote CI.

## Ghi nhận phần tồn đọng để xử lý sau Bước 10 — 2026-12-19

### Tóm tắt trạng thái trước cập nhật

Bước 7 đã có bằng chứng live cho guarded commit, receipt/checksum, tạo và xóa file, stale-generation rejection, discard và log runtime. Trạng thái vẫn PARTIAL vì các gate nghiệm thu tích hợp rộng chưa chạy đủ.

### Phần deferred

Các hạng mục sau được giữ lại để xử lý sau khi hoàn thành đến Bước 10, không coi là lỗi mới của implementation hiện tại:

1. Crash/restart/reopen recovery của overlay và receipt.
2. Isolation matrix giữa nhiều session, project và actor/profile.
3. Mutation matrix mở rộng gồm `apply_patch`, nhiều file, path policy, file lớn, duplicate request và recovery.
4. PTY/API acceptance cho `::edit`, ESC/Ctrl+C, reconnect, progress renderer và timeline ordering.
5. Disposable integration, full regression và Remote CI evidence.

### Acceptance

Bước 7 giữ trạng thái **PARTIAL — implementation và guarded-commit live evidence đã hoàn tất; các gate deferred sẽ được nghiệm thu sau Bước 10**. Không đánh dấu COMPLETED trước khi các bằng chứng deferred được chạy và ghi riêng.
