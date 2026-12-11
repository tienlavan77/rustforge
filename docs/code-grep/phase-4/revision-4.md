# `code_grep` Phase 4 — Revision 4: Hoàn thiện Staged Mutation, Diff và Commit Boundary

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md`, `revision-1.md`, `revision-2.md`, `revision-3.md`, `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`
> Trạng thái trước revision: **PARTIAL — MCP surface foundation đã có; mutation production, diff thật và durable commit còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành — không triển khai lại

Revision 1 đã tạo nền `EditWorkspace` bounded, project-scoped, immutable snapshot, path/denylist/quota/checksum evidence, `write_file`/`delete_file` staging cơ bản và server-owned workspace binding plumbing.

Revision 2 đã thêm `code_read::read_with_overlay` với precedence `EditOverlay > CodeCache > FileService`, staged checksum/error behavior và staged-symbol guard.

Revision 3 đã thêm MCP surface foundation:

- Capability/handler identities và allowlist cho 9 tool.
- Bounded schema, `additionalProperties: false`, không nhận caller `project_id`/`workspace_id`.
- Session ownership state và bind/clear helpers.
- Bound dispatch cho `edit_begin`, `edit_status`, `edit_diff`, `write_file`, `delete_file`, `edit_discard`.
- Stable workspace error mapping.
- Validation targeted pass:
  - `cargo fmt --all`: **PASS**.
  - `cargo check --all-targets`: **PASS**.
  - `edit_overlay`: **3 passed / 0 failed / 0 ignored**.
  - `code_grep`: **11 passed / 0 failed / 0 ignored**.
  - `git diff --check`: **PASS**.

### Gaps còn lại được xác nhận

1. `edit_file`, `apply_patch`, `edit_commit` vẫn bị reject bằng `edit_operation_not_implemented`.
2. `edit_diff` mới trả metadata/path bounded, chưa tạo unified diff base-versus-staged.
3. `code_read` domain overlay đã có nhưng chưa được nối vào MCP response path.
4. Chưa có atomic multi-file commit, rollback/recovery, commit-time conflict revalidation.
5. Chưa invalidate `CodeCache`, enqueue worker hoặc chứng minh publication ordering.
6. TTL, restart/orphan cleanup, reconnect, concurrency, audit/metrics và full MCP E2E còn thiếu.
7. Chưa chạy full disposable all-target; Phase 4 vẫn **PARTIAL**.

Revision 4 phải tập trung vào các gap này. Không đánh dấu production-complete chỉ vì tool đã xuất hiện trong catalog hoặc handler trả lỗi ổn định.

---

## 2. Mục tiêu Revision 4

1. Implement production mutation cho `edit_file` và `apply_patch`.
2. Implement `edit_diff` unified diff bounded, deterministic và redacted audit.
3. Wire `code_read::read_with_overlay` vào MCP `code_read` dispatch với trusted session overlay/workspace context.
4. Implement `edit_commit` preflight, conflict detection, atomic write boundary và explicit recovery state.
5. Bổ sung cache invalidation và worker enqueue ordering sau disk commit durable.
6. Bổ sung production MCP E2E cho mutation → overlay read/grep → discard/commit.
7. Giữ Phase 4 **PARTIAL** nếu chưa có recovery, publication evidence hoặc full all-target exit `0`.

---

## 3. Invariants bắt buộc

- `project_id` lấy từ trusted `Session`; không nhận project/root/workspace authorization từ arguments.
- Mọi lookup/mutation/snapshot/commit bind cả `(project_id, workspace_id)`.
- Mọi disk operation qua `FileService` và `path_policy`; MCP handler không gọi direct filesystem API.
- Hard denylist thắng edit, diff, overlay read, grep, commit và cleanup.
- Trước commit: mutation chỉ thay đổi overlay; disk/CodeCache/committed `code_search` index không đổi.
- `code_grep` không chạm `CodeCache`; staged bytes không vào `CodeCache`.
- `code_read` overlay path đọc staged bytes trực tiếp, không insert/update/evict cache.
- Không dùng committed symbol span để cắt staged content.
- Không overwrite external changes khi base checksum mismatch.
- `apply_patch` all-or-nothing trên workspace state.
- Không giữ workspace lock qua `.await`.
- Không log raw content, patch, diff, secret path, absolute root hoặc staged bytes.
- Commit retry, cleanup và recovery phải bounded/idempotent.

---

## 4. Hoàn thiện `EditWorkspace` domain

### 4.1. Entry model

Nếu hiện tại `StagedEntry::Deleted` chưa giữ checksum, sửa thành model tương đương:

```rust
Deleted {
    base_sha256: String,
}
```

Không dùng `Deleted` không có base evidence, vì commit có thể xóa thay đổi bên ngoài.

Bảo đảm:

- Modified giữ `base_sha256` gốc và cập nhật `staged_sha256`.
- Created giữ `staged_sha256`, chỉ hợp lệ nếu disk path chưa tồn tại ở lúc stage và commit.
- Created sau đó delete thì gỡ entry, không tạo Deleted marker.
- Repeated mutation cùng path không làm mất base checksum.
- Mọi checksum tính từ exact bytes, không log raw checksum nếu policy coi là sensitive.

### 4.2. `edit_file`

Input bounded:

```json
{
  "path": "src/lib.rs",
  "old_string": "old",
  "new_string": "new",
  "replace_all": false,
  "expected_sha256": "sha256:..."
}
```

Rules:

- Normalize/check denylist/quota trước khi mutate.
- Nếu file chưa staged, đọc base qua `FileService`, lưu base checksum.
- Nếu đã staged, sửa staged content hiện tại nhưng giữ base checksum gốc.
- `replace_all=false`: phải đúng 1 occurrence; zero/multiple trả lỗi ổn định.
- `replace_all=true`: giới hạn occurrence và output bytes.
- `expected_sha256`, nếu truyền, phải match content version đang sửa.
- Chỉ commit state mới sau khi mọi validation pass; lỗi không làm thay đổi overlay.

### 4.3. `apply_patch`

- Parse patch bounded, không shell/preprocessor/command execution.
- Hỗ trợ Modify/Create/Delete theo contract.
- Normalize/authorize/denylist-check toàn bộ path trước khi apply.
- Clone workspace state hoặc dùng transaction guard; apply mọi hunk trên bản tạm.
- Nếu một hunk context mismatch, path conflict, quota hoặc policy fail: rollback toàn bộ operation.
- Hỗ trợ multi-file/multi-hunk nhưng giới hạn số file, hunk, bytes và patch length.
- Kết quả deterministic theo normalized path.

### 4.4. `edit_status`

Giữ bounded/deterministic:

- state, generation, counts Modified/Created/Deleted, total bytes;
- normalized paths sort theo path;
- `truncated` khi path list vượt giới hạn;
- không trả raw staged content.

---

## 5. Unified `edit_diff`

`edit_diff` phải so sánh base disk với staged snapshot, không chỉ trả danh sách path:

1. Lấy immutable snapshot.
2. Đọc base bytes qua `FileService` theo project/path policy.
3. Sinh unified diff bounded cho Modified/Created/Deleted.
4. Sort path deterministic.
5. Giới hạn file count, hunk count, line count và response bytes.
6. Trả `truncated`/`affected_files` rõ ràng.
7. Với Deleted, diff phải biểu diễn xóa nội dung base nhưng không leak vào audit/log.
8. Nếu base đã đổi, diff phải trả stale/conflict rõ hoặc dùng snapshot base checksum đã lưu; không âm thầm so sánh sai revision.
9. `edit_diff` không mutate workspace, không ghi disk, không chạm CodeCache và không enqueue worker.

Nếu chưa có thư viện diff phù hợp, tạo domain helper bounded; không gọi subprocess `diff`.

---

## 6. Wire `code_read` MCP overlay path

Hiện `read_with_overlay` đã có ở domain nhưng MCP path vẫn dùng committed indexed-symbol read. Cần:

- Lấy trusted project và active workspace từ `Session`.
- Gọi overlay-aware read entrypoint khi request có path/range contract.
- Giữ `code_read` symbol path hiện hành cho committed source.
- Với staged Modified/Created:
  - đọc exact staged bytes;
  - trả staged checksum/source/dirty theo response contract;
  - không gắn committed symbol body/line span;
  - trả `staged_file_unindexed` nếu caller yêu cầu symbol chưa có overlay-aware index.
- Với staged Deleted: fail closed.
- Với `include_overlay=false`: bypass workspace và dùng `CodeCache > FileService`.
- Project/workspace mismatch phải fail closed.

Bổ sung E2E chứng minh MCP response thực sự dùng overlay; unit gọi `read_with_overlay` riêng không đủ.

---

## 7. `edit_commit` preflight và atomic boundary

### 7.1. Preflight toàn bộ trước write

Snapshot một generation và kiểm tra:

- workspace Active, đúng project, chưa expired;
- mọi path normalized, non-denied, root-confined, no-follow;
- Modified current disk checksum == base checksum;
- Deleted current disk checksum == base checksum;
- Created path chưa tồn tại;
- quota/file count/bytes hợp lệ;
- không duplicate/conflicting operations.

Nếu fail: không ghi path nào, workspace không thành Committed, trả category ổn định:

```text
base_changed
created_path_exists
workspace_expired
workspace_not_found
commit_in_progress
filesystem_unavailable
```

### 7.2. Atomic multi-file write

Dùng abstraction atomic production trong `FileService`:

- temp file cùng project root, tên opaque, confined;
- validate tất cả temp paths trước write;
- fsync/rename/delete semantics document rõ;
- manifest/recovery marker bounded nếu cần restart;
- rollback hoặc recovery state nếu lỗi giữa chừng;
- không xóa overlay trước disk durable và recovery state an toàn;
- retry idempotent, không ghi/xóa ngoài staged set.

Nếu FileService chưa có multi-file atomic abstraction, implement abstraction ở FileService trước; không workaround bằng direct `std::fs` trong MCP adapter.

### 7.3. Post-commit ordering

Bắt buộc:

```text
immutable preflight
  -> durable disk commit
  -> CodeCache.invalidate(project_id, affected_paths)
  -> mark workspace Committed / clear binding
  -> enqueue worker/index update
  -> bounded response
```

- Invalidate cache chỉ sau disk commit thành công.
- `code_grep` thấy disk mới ngay sau commit.
- `code_read` không trả cache cũ.
- `code_search` giữ committed index cũ cho tới worker/index transaction commit.
- Chỉ claim symbol/checksum mới sau publication success.
- Invalidation/enqueue failure phải có error/recovery telemetry, không báo success giả.

---

## 8. TTL, reconnect và concurrency

Implement/test:

- TTL Active/Committing; expired workspace reject mutation/commit.
- Restart/orphan cleanup không auto-commit.
- Reconnect chỉ reattach workspace còn đúng owner/project/TTL/state.
- Concurrent snapshot/read/grep thấy immutable generation.
- Concurrent mutation/commit/discard có state transition duy nhất, không deadlock.
- Không giữ lock qua await; cleanup bounded/idempotent.

---

## 9. Production test matrix

### Unit

- `edit_file` occurrence/expected checksum/repeated edit.
- `apply_patch` all-or-nothing, context mismatch, overlapping hunk, create/delete.
- Deleted base checksum và conflict categories.
- Diff bounds/deterministic ordering/truncation.
- Commit state machine/recovery/idempotency.
- Cache invalidation and worker enqueue ordering.
- TTL/quota/reconnect/concurrency.

### Integration/MCP E2E

```text
bound session
  -> edit_begin
  -> code_read committed
  -> edit_file / apply_patch / write_file / delete_file
  -> edit_status / edit_diff
  -> MCP code_grep(include_overlay=true)
  -> MCP code_read(include_overlay=true)
  -> assert code_search remains committed-only
  -> edit_discard
  -> assert disk/cache/index unchanged

new edit_begin
  -> mutation
  -> edit_commit
  -> assert disk/code_grep/code_read new view
  -> assert CodeCache invalidated
  -> assert worker enqueue through production path
  -> wait worker/index transaction
  -> assert code_search new checksum/symbol
```

Không tạo live relation/index bằng direct SQL trong acceptance test.

---

## 10. Validation gate

Chạy các target thực sự tồn tại:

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

Nếu target không tồn tại hoặc bị blocked, ghi chính xác `not present`/`blocked`; không tự tạo PASS. Sau targeted gate phải chạy full disposable-schema all-target regression và ghi exact passed/failed/ignored/exit code, cleanup, ignored và environment failures riêng.

---

## 11. Definition of Done Revision 4

Revision 4 chỉ được ghi **COMPLETED / ACCEPTED** khi:

1. `edit_file` và `apply_patch` production path pass, all-or-nothing và không ghi disk trước commit.
2. `edit_diff` trả unified diff bounded/deterministic, không chỉ metadata.
3. MCP `code_read` thực sự dùng overlay path và giữ CodeCache non-interference.
4. Modified/Created/Deleted base checksum/conflict preflight pass.
5. Multi-file commit atomic/recovery/idempotency pass qua FileService.
6. CodeCache invalidation chỉ sau disk commit durable.
7. Worker enqueue/publication ordering pass; `code_search` committed-only trước publication.
8. TTL/restart/reconnect/concurrency pass.
9. Audit/error/output không leak content/patch/secret/unauthorized identity.
10. MCP E2E discard và commit pass.
11. Phase 1–3 regression và full disposable all-target regression exit `0`; ignored tests tách riêng.
12. `phase-4/report.md` được đọc/tóm tắt trước khi append evidence Revision 4.

Thiếu mutation production, unified diff, MCP read overlay, commit recovery, cache/index evidence hoặc full aggregate exit `0` thì giữ **PARTIAL**.

---

## 12. Quy trình cập nhật report

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc toàn bộ report hiện tại gồm baseline và Revision 1–3.
2. Tóm tắt status, implemented scope, validation, failures, ignored, blocked và boundary.
3. Chỉ append evidence mới của Revision 4; không lặp lại registry/schema hoặc `code_read` domain foundation như phần mới.
4. Tách MCP dispatch, mutation, diff, read overlay, commit/recovery, cache invalidation, worker/index, concurrency và full suite.
5. Không cộng targeted runs thành aggregate PASS.
6. Nếu full run exit khác `0`, ghi chính xác FAILED/BLOCKED.
7. Chỉ cập nhật aggregate `docs/code-grep/report.md` sau khi report chi tiết ổn định.
