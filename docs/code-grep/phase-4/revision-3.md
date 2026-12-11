# `code_grep` Phase 4 — Revision 3: MCP Edit Tools, Commit Atomic và Publication Ordering

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md`, `revision-1.md`, `revision-2.md`, `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`
> Trạng thái trước revision: **PARTIAL — `code_read` overlay đã có; MCP edit lifecycle và durable commit pipeline còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành — không triển khai lại

Revision 1 đã tạo nền `EditWorkspace` bounded, project-scoped, có immutable snapshot, path/denylist/quota/checksum evidence, `write_file`/`delete_file` staging cơ bản và `code_grep` server-owned workspace binding.

Revision 2 đã bổ sung:

- `code_read::read_with_overlay` với precedence:

```text
EditOverlay > CodeCache > FileService
```

- `Modified`/`Created` staged bytes được đọc trực tiếp từ immutable snapshot.
- `Deleted` staged file fail closed.
- Staged checksum và expected checksum behavior.
- Staged file không bị đọc bằng committed line span cũ; indexed symbol trên file dirty trả `staged_file_unindexed`.
- `code_grep` tiếp tục không chạm `CodeCache`.
- Targeted validation:
  - `code_grep`: **11 passed / 0 failed / 0 ignored**.
  - `code_read` lib: **14 passed / 0 failed / 0 ignored**.
  - `cargo fmt`: **PASS**.
  - `cargo check --all-targets`: **PASS**.
  - `git diff --check`: **PASS**.

### Gaps còn lại được xác nhận trong report

1. Chưa expose MCP registry/schema/handler cho 9 edit tools.
2. `edit_begin` chưa bind workspace; commit/discard/expire/reconnect chưa quản lý binding lifecycle.
3. Chưa có `edit_file`, `apply_patch`, `edit_diff` production path.
4. Chưa có atomic multi-file commit, rollback/recovery hoặc commit-time conflict revalidation.
5. Chưa invalidate `CodeCache` và enqueue worker sau commit.
6. Chưa có TTL, restart/orphan cleanup, audit/metrics, concurrent commit tests và full MCP E2E.
7. Chưa chạy full disposable all-target acceptance; Phase 4 vẫn **PARTIAL**.

Revision 3 chỉ xử lý các gap trên. Không sửa lại `code_grep` semantics hoặc `code_read` overlay đã có evidence, trừ khi integration test phát hiện regression thực tế.

---

## 2. Mục tiêu Revision 3

1. Đăng ký và dispatch đầy đủ bộ MCP edit tools trên trusted bound stdio:

```text
edit_begin
edit_status
edit_diff
edit_file
write_file
delete_file
apply_patch
edit_commit
edit_discard
```

2. Hoàn thiện server-owned `Session.active_workspace_id` lifecycle.
3. Hoàn thiện staged mutation semantics và all-or-nothing `apply_patch`.
4. Implement commit qua `FileService` với preflight, conflict detection, atomic multi-file write và recovery.
5. Invalidate `CodeCache` đúng thời điểm và enqueue worker sau disk commit durable.
6. Giữ `code_search` committed-only trước worker publication và chỉ thấy revision mới sau index transaction commit.
7. Bổ sung production MCP E2E, concurrency/recovery evidence và chạy full disposable all-target regression.

---

## 3. Invariants không được phá

- `project_id` chỉ lấy từ trusted `Session`; không nhận `project_id`, `root` hoặc caller authorization trong arguments.
- Caller không được truyền hoặc override `workspace_id`.
- Mọi lookup/mutation/snapshot/commit bind cả `(project_id, workspace_id)`.
- Mọi filesystem operation đi qua `FileService`/path policy; MCP handler không gọi direct `std::fs`.
- Hard denylist thắng stage, read, grep, diff, commit và cleanup.
- Mutation trước commit chỉ thay đổi overlay; disk, `CodeCache` và committed `code_search` index không đổi.
- `code_grep` không insert/update/evict `CodeCache`.
- Staged bytes không bao giờ xuất hiện trong `CodeCache` hoặc committed search index.
- Không overwrite external change khi `base_sha256` không còn khớp.
- Không giữ workspace lock qua `.await`; snapshot/commit dùng immutable generation.
- Audit/error không log raw content, patch, matched text, secret path, absolute root hoặc staged bytes.
- Commit/retry/cleanup bounded và idempotent.

---

## 4. MCP registry, schema và dispatch

### 4.1. Registry consistency

Cập nhật nhất quán các lớp MCP hiện hành, không chỉ thêm descriptor:

- `ToolCapability`/`ToolHandler` hoặc capability group cho edit tools.
- Builtin descriptor và JSON schema.
- Persistence catalog/projection.
- Handler allowlist và bound stdio discovery.
- Dispatch `tools/call` tới production `EditWorkspace`/`FileService` path.
- HTTP/unbound filtering: edit tools không được expose khi thiếu trusted project context.
- Stable error mapping, không leak filesystem/stack trace/content.

Kiểm tra catalog count/projection tests sau khi thêm 9 builtin tools; không cập nhật một projection mà bỏ sót projection khác.

### 4.2. Schema rules chung

- `additionalProperties: false`.
- Không có `project_id`, `root`, `workspace_id` trong request schema.
- String/path/content/patch có max length/bytes rõ ràng.
- Array max-items và nested hunk limits rõ ràng.
- Numeric fields bounded, không nhận fractional number cho integer.
- Invalid request phải bị reject trước filesystem/index side effect.

### 4.3. Lifecycle dispatch

#### `edit_begin`

- Chỉ bound stdio session.
- Tạo opaque workspace server-side, bind atomically vào `Session.active_workspace_id`.
- Nếu đã có active workspace: `workspace_already_active`, không overwrite binding.
- Trả state, version, TTL/quota metadata bounded.

#### `edit_status`

- Chỉ đọc active workspace trong trusted session.
- Trả state, generation, counts Modified/Created/Deleted, total bytes, bounded normalized path list và `truncated`.
- Không trả raw content hoặc sensitive checksum nếu policy không cho phép.

#### `edit_diff`

- Lấy immutable snapshot và tạo unified diff bounded giữa base disk và staged content.
- Hỗ trợ filter một path nhưng path vẫn phải normalize/authorize/denylist-check.
- Trả `truncated` nếu diff vượt giới hạn.
- Không ghi diff raw vào audit.

#### `edit_discard`

- Chuyển Active workspace thành Aborted và clear binding sau state transition thành công.
- Không ghi disk, không invalidate CodeCache, không enqueue worker.
- Idempotency và behavior với workspace absent/expired phải ổn định.

#### `edit_commit`

- Chỉ active workspace; một commit duy nhất được chạy.
- Chuyển `Active -> Committing` trước preflight.
- Thành công mới chuyển `Committed`, clear binding và trả affected paths/counts.
- Conflict/write/recovery failure không được trả committed.

---

## 5. Staged mutation tools

### 5.1. `edit_file`

Input bounded:

```json
{
  "path": "src/lib.rs",
  "old_string": "...",
  "new_string": "...",
  "replace_all": false,
  "expected_sha256": "sha256:..."
}
```

Rules:

- Lần đầu đọc base qua `FileService`, lưu `base_sha256`.
- Lần sau áp dụng trên staged content nhưng giữ nguyên base checksum gốc.
- `replace_all=false` yêu cầu đúng một occurrence; zero/multiple là lỗi.
- `expected_sha256` phải kiểm tra đúng content version đang bị sửa.
- Update staged bytes và staged checksum chỉ sau khi toàn bộ validation pass.
- Không ghi disk/CodeCache.

### 5.2. `write_file`

- Path chưa tồn tại -> `Created`.
- Path tồn tại -> `Modified`, giữ base checksum.
- Repeated write không làm mất base evidence.
- Kiểm tra path policy, denylist, quota, max file bytes và content policy trước khi thay state.

### 5.3. `delete_file`

- File disk tồn tại -> `Deleted` với `base_sha256`.
- File vừa Created trong workspace -> remove overlay entry, không tạo Deleted marker.
- Commit phải kiểm tra base checksum trước khi xóa.

Cần sửa model nếu `StagedEntry::Deleted` hiện chưa giữ base evidence; không dùng một checksum tạm hoặc bỏ qua race.

### 5.4. `apply_patch`

- Parse patch bounded, không shell/preprocessor/command execution.
- Hỗ trợ Modify/Create/Delete theo contract.
- Normalize và authorize toàn bộ paths trước khi apply.
- Apply trên clone/transactional workspace state.
- Nếu một hunk/path/quota/denylist check fail, rollback toàn bộ operation; không để patch nửa vời.
- Test duplicate hunk, context mismatch, overlapping hunk, create/delete conflict và multi-file failure.

---

## 6. Commit, conflict và recovery

### 6.1. Preflight snapshot

Trước khi ghi bất kỳ file nào:

- Workspace còn Active/Committing hợp lệ.
- Project authorization, root và path policy còn hợp lệ.
- Modified: current disk checksum == base checksum.
- Deleted: current disk checksum == base checksum.
- Created: path vẫn chưa tồn tại.
- Quota/count/bytes hợp lệ.
- Symlink/no-follow/denylist được recheck ngay trước write.
- Không có duplicate/conflicting staged operations.

Nếu một check fail, không được ghi file nào và trả category ổn định:

```text
base_changed
created_path_exists
workspace_expired
workspace_not_found
commit_in_progress
filesystem_unavailable
```

### 6.2. Atomic multi-file write

- Dùng atomic abstraction trong `FileService`; không direct filesystem access từ MCP handler.
- Temporary files phải nằm trong project root, tên opaque, confined và denylist-safe.
- Pre-stage mọi temporary content trước rename nếu contract hỗ trợ.
- Ghi manifest/recovery metadata bounded khi cần restart recovery.
- Nếu lỗi giữa chừng: rollback các path đã đổi hoặc chuyển sang recovery state rõ ràng.
- Recovery/retry idempotent; không ghi trùng, không xóa ngoài staged set.
- Không xóa overlay trước khi disk commit durable và recovery state an toàn.

### 6.3. Post-commit ordering

Bắt buộc:

```text
immutable preflight snapshot
  -> disk commit durable via FileService
  -> CodeCache.invalidate(project_id, affected_paths)
  -> workspace Committed / clear overlay binding
  -> enqueue worker/index update
  -> return bounded result
```

- Invalidate `CodeCache` chỉ sau disk commit thành công.
- Nếu invalidation/enqueue lỗi, trả trạng thái recovery/error rõ; không claim full success.
- `code_grep` thấy disk mới ngay sau commit, không cần CodeCache.
- `code_read` không trả cache cũ sau invalidation.
- `code_search` vẫn giữ committed index cũ cho tới khi worker/index transaction commit.
- Chỉ sau publication thành công mới claim `code_search` thấy symbol/checksum mới.

---

## 7. TTL, restart và concurrency

Implement và test:

- TTL cho Active/Committing workspace.
- Expired workspace reject mutation/commit.
- Restart/orphan cleanup không tự động commit staged bytes.
- Cleanup retry/idempotency và bounded memory release.
- Concurrent snapshot/read/grep thấy một generation hợp lệ.
- Concurrent mutation/commit/discard không deadlock và chỉ một transition thắng.
- Session reconnect chỉ reattach nếu ownership, project, TTL và state còn hợp lệ; nếu không fail closed.
- Không giữ RwLock/Mutex guard qua await.

---

## 8. Production test matrix

### Unit

- Registry/schema validator: unknown properties, bounds, nullable/mutual exclusion.
- Session active-workspace exclusivity và clear/reattach.
- `edit_file` occurrence semantics.
- Repeated mutation giữ base checksum.
- Created/Modified/Deleted transitions.
- All-or-nothing patch.
- Conflict categories và state transitions.
- TTL/quota/recovery/idempotent cleanup.

### Integration

- `edit_begin -> write/edit/delete -> status/diff` production path.
- `code_grep` overlay trước commit và disk-only view.
- `code_read` overlay precedence và CodeCache non-interference (đã có baseline Revision 2, phải giữ regression).
- Project A/B isolation cho status/diff/mutation/commit/discard.
- Atomic multi-file commit success.
- Modified/Deleted conflict và Created race.
- Disk failure + rollback/recovery.
- CodeCache invalidation sau disk durable.
- Worker enqueue sau commit; index publication sau worker transaction.

### MCP E2E

```text
bound session
  -> edit_begin
  -> code_search committed-only
  -> code_read committed source
  -> edit_file / write_file / delete_file / apply_patch
  -> edit_status / edit_diff
  -> code_grep(include_overlay=true)
  -> code_read(include_overlay=true)
  -> assert code_search unchanged
  -> edit_discard
  -> assert disk/cache/index unchanged

new edit_begin
  -> mutation
  -> edit_commit
  -> assert disk/code_grep/code_read new view
  -> assert CodeCache invalidated
  -> assert worker enqueued through production path
  -> wait for worker/index transaction
  -> assert code_search new checksum/symbol
```

Không insert live index/relation bằng direct SQL trong acceptance tests.

---

## 9. Validation gate

Chỉ chạy target thực sự tồn tại và ghi rõ target absent/blocked:

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --lib edit_overlay --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test edit_session --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo clippy --lib --tests
git diff --check
```

Sau targeted validation:

- Chạy full disposable-schema all-target regression.
- Serial test threads nếu harness yêu cầu.
- Ghi exact passed/failed/ignored/exit code.
- Tách local, ignored, blocked/environment và remote CI evidence.
- Cleanup schema/process/fixtures do run tạo.

Targeted PASS không thay thế full acceptance.

---

## 10. Definition of Done Revision 3

Revision 3 chỉ được ghi **COMPLETED / ACCEPTED** khi:

1. Tất cả 9 edit tools có registry, schema, persistence, allowlist và bound stdio dispatch nhất quán.
2. `edit_begin` bind active workspace server-side; commit/discard/expiry/reconnect xử lý binding đúng policy.
3. `edit_file`, `write_file`, `delete_file`, `apply_patch` chỉ mutate overlay và pass quota/security/atomic semantics.
4. `edit_diff` và `edit_status` bounded, deterministic, không leak content/secret.
5. `code_grep` overlay regression pass và vẫn không chạm `CodeCache`.
6. `code_read` overlay regression pass; staged bytes không vào `CodeCache` và staged symbol guard không bị phá.
7. Preflight conflict cho Modified/Deleted/Created pass production path.
8. Multi-file commit atomic, rollback/recovery và retry idempotency pass.
9. CodeCache invalidation chỉ sau disk commit durable.
10. Worker enqueue/publication ordering pass; `code_search` committed-only trước publication.
11. TTL/restart/orphan cleanup/concurrency/reconnect pass.
12. Audit/error/output không leak raw content, patch, secret hoặc unauthorized identity.
13. Phase 1–3 regression và full disposable all-target regression exit `0`; ignored tests tách riêng.
14. `phase-4/report.md` được đọc, tóm tắt và append evidence Revision 3 đúng workflow.

Nếu thiếu MCP E2E, commit recovery, cache invalidation, worker publication hoặc full aggregate exit `0`, giữ trạng thái **PARTIAL**.

---

## 11. Quy trình cập nhật report

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc toàn bộ report hiện tại, gồm baseline, Revision 1 và Revision 2.
2. Tóm tắt status, completed scope, validation, failures, ignored, blocked và out-of-scope boundary.
3. Chỉ append thay đổi/evidence Revision 3; không ghi lại `EditWorkspace` foundation hoặc `code_read` overlay như implementation mới.
4. Tách evidence cho registry/dispatch, session lifecycle, mutations, diff/status, commit/recovery, cache invalidation, worker/index, concurrency, MCP E2E và full suite.
5. Không cộng targeted runs thành aggregate PASS.
6. Nếu full run exit khác `0`, ghi chính xác FAILED/BLOCKED và nguyên nhân đã xác minh.
7. Chỉ sau khi report chi tiết ổn định mới cập nhật aggregate `docs/code-grep/report.md` bằng summary Phase 4.
