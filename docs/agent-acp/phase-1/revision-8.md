# Agent ACP — Phase 1, Revision 8: Mở staged-edit an toàn qua EditWorkspace

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 7. Trạng thái đầu vào: **PARTIAL**. Revision 7 đã nghiệm thu local read-only ACP → MCP ForgeRust với bốn reader qua FileService, nhưng write tools vẫn bị từ chối. Revision 8 hướng dẫn mở staged-edit có kiểm soát qua EditWorkspace; không ghi trực tiếp file thật, không tự động commit và không biến fixture thành live Codex/Claude evidence.

## 1. Mục tiêu Revision 8

Mở rộng flow hiện tại từ:

```text
ACP → MCP ForgeRust → registry admission → FileService read
```

thành:

```text
ACP → MCP ForgeRust → registry admission
  → EditWorkspace overlay
  → edit_status/edit_diff
  → host approval riêng
  → edit_commit qua FileService + durable journal
```

Phải giữ ba nguyên tắc:

1. Agent chỉ được stage thay đổi trong overlay thuộc session hiện tại.
2. File thật không đổi trước khi host approval cho commit.
3. `edit_commit` không thể được tạo approval bằng prompt, MCP arguments hoặc ACP permission.

Revision 8 không yêu cầu live Codex/Claude. Live adapter, external MCP discovery isolation, OS runner isolation và remote CI tiếp tục được báo cáo riêng.

## 2. Trạng thái đầu vào đã được chứng minh

Các bằng chứng local từ Revision 7 được giữ nguyên, không tính lại thành validation mới:

- BoundMcpSession loopback, credential opaque, TTL và cleanup;
- project identity bind server-side;
- `tools/list` và admission dùng read-only registry snapshot;
- `file_read`, `code_read`, `code_search`, `code_grep` đi qua FileService;
- scope override, tool mutation, shell/terminal và server ngoài policy bị từ chối;
- fake ACP adapter gọi MCP thật qua bridge;
- full aggregate gần nhất: `399 passed / 0 failed / 1 ignored`.

Các kết quả này không chứng minh write flow, commit approval, adapter upstream hoặc OS sandbox.

## 3. P0 — Thiết kế capability profile staged-edit

Tách rõ hai profile:

```text
direct_text_only
  servers = []
  tools = []
  no project binding

forgerust_read_only
  servers = [forgerust]
  tools = [file_read, code_read, code_search, code_grep]
  writes = denied

forgerust_staged_edit
  servers = [forgerust]
  tools = readers
          + edit_begin/edit_status/edit_diff
          + edit_file/write_file/delete_file/apply_patch
  edit_commit = host-approval-gated
```

`mcpServers=[]` chỉ dành cho `direct_text_only`; không dùng nó làm fallback cho hai profile ForgeRust.

Profile `forgerust_staged_edit` chỉ được tạo bởi trusted ForgeRust host. Agent không được chọn profile, thêm tool, sửa server definition hoặc tự nâng read-only thành staged-edit.

Trước khi mở profile, host phải xác minh:

- session/project authorization;
- EditWorkspace thuộc đúng session;
- overlay policy và giới hạn dung lượng;
- adapter declaration đúng server `forgerust`;
- không có external/user/project MCP merge ngoài policy;
- cleanup policy sau completion/error/cancel;
- approval provider sẵn sàng cho commit.

Nếu một điều kiện thiếu, trả `profile_unavailable[forgerust_staged_edit]` trước prompt và cleanup MCP resources.

## 4. P0 — Bind EditWorkspace vào MCP Session

### 4.1 Session ownership

Mở rộng `src/modules/mcp/server.rs::Session` theo hướng tái sử dụng field hiện có:

- `edit_workspace` phải được tạo hoặc lấy từ trusted host session;
- `active_workspace_id` phải bind với opaque MCP/session handle;
- mọi workspace handle phải kiểm tra project/session ownership;
- không nhận `workspace_id`, transaction ID hoặc project ID từ agent để chọn workspace;
- session A không thể xem hoặc mutate overlay của session B;
- khi MCP session đóng, policy phải xác định rõ discard hoặc host-retain overlay.

Không tạo một EditWorkspace riêng trong ACP command nếu nó có thể đi vòng MCP `Session`.

### 4.2 Workspace lifecycle

Flow chuẩn:

```text
create bound MCP session
  → create EditWorkspace only for staged profile
  → expose edit_begin
  → stage zero or more edits
  → inspect status/diff
  → request host approval
  → commit or discard
  → close MCP/ACP session
```

`edit_begin` phải idempotent theo session hoặc trả lỗi rõ nếu workspace đã active. Không dùng agent-supplied transaction ID làm identity.

Khi ACP kết thúc mà chưa approval:

- mặc định không commit;
- discard overlay hoặc chuyển sang host-retained pending state theo policy đã chọn;
- không để adapter exit làm implicit approval.

## 5. P0 — Implement staged tools qua existing boundaries

Chỉ expose các tool sau sau khi từng tool có schema bounded và test:

```text
edit_begin
edit_status
edit_diff
edit_file
write_file
delete_file
apply_patch
```

### Read/status tools

- `edit_begin`: tạo/bind workspace của session hiện tại;
- `edit_status`: trả trạng thái bounded của overlay, không lộ dữ liệu ngoài project;
- `edit_diff`: trả diff bounded, có filtering/output limit và không đọc direct path ngoài FileService.

### Mutation tools

- `edit_file`, `write_file`, `delete_file`, `apply_patch` chỉ ghi overlay;
- validate project-relative paths bằng FileService;
- giữ checksum/base revision nếu EditWorkspace yêu cầu optimistic concurrency;
- reject absolute path, traversal, symlink escape và cross-project handle;
- giới hạn patch/file size, số file và tổng overlay bytes;
- không ghi source thật, database hoặc `.git` trực tiếp;
- không nhận shell command, executable, endpoint, credential hoặc approval field.

Tool result phải phân biệt:

```text
staged_success
validation_error
conflict
limit_exceeded
workspace_unavailable
session_scope_denied
```

Không biến lỗi stage thành commit success.

## 6. P0 — Approval-gated `edit_commit`

`edit_commit` phải là một host-controlled operation, không phải unrestricted MCP agent tool.

Thiết kế bắt buộc:

1. Agent có thể yêu cầu commit hoặc host UI có thể hiển thị pending diff.
2. Host tạo approval state ngoài prompt/tool arguments.
3. Approval state bind với session, project, workspace, diff/base checksum và expiry.
4. Host kiểm tra diff hiện tại vẫn khớp approval snapshot.
5. Chỉ sau kiểm tra đó mới gọi commit service.
6. Commit dùng FileService, durable journal và transaction production hiện có.
7. Commit thành công mới thay đổi file thật và cập nhật checksum/index invalidation cần thiết.
8. Mọi mismatch, expiry, cross-session hoặc changed diff đều reject.
9. Approval một lần; không replay được sau commit/discard/expiry.
10. Không log approval token hoặc raw diff.

Không đặt approval trong:

- prompt;
- tool arguments do agent sinh;
- environment của adapter;
- argv hoặc MCP server definition;
- một boolean mutable mà agent session có thể set.

Nếu host chưa có approval service, giữ `edit_commit` ở `NOT IMPLEMENTED`, không giả lập approval bằng test flag production.

## 7. P0 — Registry policy và admission

Cập nhật registry snapshot/policy để phân biệt:

```text
read-only snapshot
staged-edit snapshot
```

Cả `tools/list` và `admit_tool` phải dùng cùng snapshot của profile. Không chỉ thêm tên tool vào catalog rồi quên admission.

Admission phải kiểm tra:

- profile capability;
- trusted session/workspace binding;
- tool schema và bounded arguments;
- FileService path/checksum policy;
- approval state riêng cho commit;
- tool không thể gọi registry mutation, shell hoặc terminal.

Nếu client gửi staged-edit tool trong `forgerust_read_only`, trả `capability_denied`, không tự nâng profile.

## 8. P1 — ACP orchestration và cleanup

Trong `src/cli/commands/agent.rs`, giữ orchestration tách khỏi handler:

```text
validate trusted host profile
  → create BoundMcpSession
  → bind EditWorkspace for staged profile
  → build adapter-specific declaration
  → spawn adapter
  → verify MCP readiness and staged catalog
  → session/prompt
  → stage/read diff as requested
  → pause for host approval if commit requested
  → commit/discard explicitly
  → stop adapter/bridge
  → close MCP session
  → discard or retain overlay per policy
```

Nếu adapter disconnect khi overlay còn pending:

- không commit;
- stop bridge and MCP;
- preserve or discard only according to explicit host policy;
- report `pending_changes_not_committed` if retained;
- never call implicit cleanup commit.

Cleanup phải chạy ở success, error, ACP EOF, MCP EOF, timeout, cancel, spawn failure, readiness failure và future cancellation. Ghi metadata bounded, không raw tool payload.

## 9. P1 — Test matrix

### 9.1 Unit/policy

- read-only profile không expose staged tools;
- staged profile expose đúng staged allowlist;
- `edit_commit` không có unrestricted agent path;
- scope/workspace/transaction override bị reject;
- path, patch, file count và overlay size limits;
- approval snapshot checksum, expiry, single-use và session binding;
- changed diff sau approval bị reject;
- errors không lộ token, root path hoặc raw diff.

### 9.2 Integration: real ForgeRust MCP + EditWorkspace

Dùng ít nhất hai project và hai ACP/MCP session:

- session A stage file A; file thật chưa đổi;
- `edit_status` và `edit_diff` chỉ thấy overlay A;
- session B không đọc/mutate overlay A;
- project B không thể được chọn bằng arguments;
- traversal/absolute/symlink escape bị FileService từ chối;
- `write_file`, `delete_file`, `apply_patch` stage đúng overlay;
- discard xóa overlay mà không đổi file thật;
- ACP completion/error/cancel không commit implicit;
- `edit_commit` thiếu approval bị reject;
- approval đúng session/checksum commit đúng file qua production path;
- approval cũ, khác checksum, khác workspace hoặc khác session bị reject;
- retry/duplicate commit không tạo commit kép.

Không dùng direct `std::fs` để chứng minh production write path. Có thể đọc expected fixture setup qua test helper, nhưng mutation acceptance phải đi qua FileService/EditWorkspace.

### 9.3 Adapter contract

Giữ test độc lập cho Codex và Claude:

- staged declaration đúng backend wire contract;
- catalog chỉ mở staged tools khi host profile cho phép;
- adapter không tự thêm server/tool;
- disconnect không tạo implicit commit;
- permission request không được xem là host approval;
- Claude version gate và Codex discovery gate vẫn fail-closed.

Nếu chưa có upstream adapter fixture riêng, ghi `NOT VERIFIED`; không lặp literal fake adapter hai lần để claim independent evidence.

## 10. Logging và security evidence

Cho phép log:

- profile kind (`read_only` hoặc `staged_edit`);
- bounded lifecycle milestone;
- tool name không nhạy cảm;
- staged/committed/discarded status;
- cleanup status;
- checksum dạng fingerprint đã redacted nếu cần correlation.

Không log:

- raw prompt, patch, diff, file bytes;
- approval token, MCP token hoặc auth header;
- root path, provider credential hoặc raw adapter stderr;
- arbitrary tool arguments.

Kiểm tra argv/env/stdout/stderr của bridge và adapter fixture không chứa approval/MCP secret. Không dùng log absence làm bằng chứng OS-level secret isolation.

## 11. Validation và report

Sau source change chạy tuần tự:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report riêng:

- read-only regression (giữ evidence Revision 7);
- staged overlay mutation;
- discard/no-implicit-commit;
- approval-gated commit;
- project/session isolation;
- adapter-specific contract;
- cleanup/orphan;
- live Codex/Claude;
- OS runner isolation;
- remote CI.

Không cộng targeted counts vào full aggregate. Test ignored phải ghi rõ và không tính PASS. Schema disposable phải có ownership/cleanup chính xác; không drop theo prefix hoặc sửa config global.

## 12. Definition of Done

Revision 8 chỉ đạt staged-edit local khi:

1. ACP/MCP staged profile tạo EditWorkspace đúng trusted session.
2. Tất cả mutation trước commit chỉ ở overlay, file thật giữ nguyên.
3. `edit_status`/`edit_diff` không vượt project/session boundary.
4. `edit_commit` không unrestricted và chỉ chạy sau approval state host-bound.
5. Approval bind checksum/workspace/session, expiry và single-use.
6. Conflict, changed diff, cross-session và duplicate commit đều bị reject.
7. Success/error/EOF/timeout/cancel/disconnect không tạo implicit commit.
8. FileService, journal và production commit path được exercise thật.
9. Codex/Claude live và OS isolation vẫn được claim riêng, không suy từ fixture.
10. Phase 1 tiếp tục PARTIAL nếu thiếu live/isolation/remote gates.

Nếu approval service hoặc EditWorkspace production API chưa đủ để thỏa các điều kiện trên, trạng thái đúng là `NOT IMPLEMENTED` hoặc `NOT VERIFIED`; không mở write tools chỉ để làm test xanh.
