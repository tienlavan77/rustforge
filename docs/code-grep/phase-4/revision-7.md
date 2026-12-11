# `code_grep` Phase 4 — Revision 7: Durable File Commit, Job Enqueue và Recovery Acceptance

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md`, `revision-6.md`, `revision-5.md`, `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`
> Trạng thái trước revision: **PARTIAL — multi-file commit đã fail-closed; durable transaction, recovery và worker publication chưa triển khai**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành — không triển khai lại

Phase 4 đã có các nền tảng sau:

- `EditWorkspace` project-scoped với immutable overlay snapshot, quota, path policy, hard denylist và checksum evidence.
- `code_grep` đọc overlay trước disk và không chạm `CodeCache`.
- `code_read` domain có overlay precedence và staged-symbol guard.
- MCP registry/schema/session surface cho chín edit tools.
- `edit_file`, `write_file`, `delete_file`, `apply_patch` bounded staging và `edit_diff` bounded textual output.
- `CodeCache` eviction sau commit thành công.
- `Revision 6` đã thêm `RecoveryRequired`, empty-workspace terminal no-op và **từ chối multi-file commit trước khi ghi** để không tạo partial-success giả.

Report Revision 6 ghi nhận validation targeted:

- `cargo fmt --all`: **PASS**;
- `cargo check --all-targets`: **PASS**;
- `code_grep`: **11 passed / 0 failed / 0 ignored**;
- `edit_overlay`: **3 passed / 0 failed / 0 ignored**;
- `git diff --check`: **PASS**.

### Gaps thực tế còn lại

1. Chưa có durable prepare/publish manifest, backup artifact hoặc recovery manager.
2. Multi-file commit đang fail-closed bằng `recovery_required`; chưa có production path thành công.
3. Single-file commit chưa có durable receipt/post-processing pending state.
4. `IndexJobQueue::enqueue` đã tồn tại và có project-scoped dedup theo `(project_id, path, pending/processing)`, nhưng chưa được nối từ MCP commit với checksum/event chính xác.
5. Chưa có production evidence tách các mốc disk durable → cache invalidation → durable job → worker index transaction → publication → `code_search` visibility.
6. Patch grammar/diff classification, TTL/reconnect/restart/concurrency và audit metrics còn thiếu.
7. Chưa chạy MCP E2E hoặc full disposable all-target; Phase 4 vẫn **PARTIAL**.

Revision 7 phải biến fail-closed guard thành một commit boundary production có recovery được kiểm chứng. Không bỏ guard multi-file chỉ để làm acceptance xanh.

---

## 2. Mục tiêu Revision 7

1. Bổ sung transaction/manifest boundary trong `FileService` cho commit một hoặc nhiều file.
2. Implement prepare, durable publish, rollback/recovery và restart reconciliation.
3. Nối MCP `edit_commit` tới `IndexJobQueue::enqueue` qua production path với `project_id`, normalized path, event type và source checksum đúng.
4. Bảo đảm CodeCache eviction chỉ sau disk durable và job enqueue có receipt/retry state rõ.
5. Bổ sung production tests cho failure injection, restart recovery, queue dedup và search publication ordering.
6. Hoàn thiện acceptance evidence, không claim Phase 4 completed nếu còn thiếu full aggregate hoặc recovery path.

Không mở rộng `code_read` thành file-range tool. Không thay đổi quyết định kiến trúc `code_grep` không chạm `CodeCache`.

---

## 3. Invariants bắt buộc

- `project_id` lấy từ trusted session và phải bind trong mọi manifest, FileService operation, queue insert/update và worker/index query.
- Mọi path, temp file, backup và manifest đều root-confined, no-follow, hard-denylist-safe và không được xuất hiện như project source.
- MCP handler không gọi direct filesystem API; FileService là boundary duy nhất.
- Staged bytes không vào `CodeCache` hoặc committed `code_search` index.
- Không overwrite external changes khi base checksum không khớp.
- Không biến `FileServiceError` thành Created-not-found.
- Không claim `code_search` current chỉ vì queue đã enqueue.
- Worker job chỉ completed sau index transaction commit; lỗi phải failed/retry.
- Recovery/retry/cleanup bounded, deterministic và idempotent.
- Không log raw content, patch, diff, backup bytes, secret path hoặc staged bytes.

---

## 4. P0 — Implement durable commit trong FileService

### 4.1. Transaction contract

Tạo abstraction production tương đương:

```rust
commit_workspace(
    project_id: u64,
    workspace_id: &str,
    generation: u64,
    operations: &[CommitOperation],
) -> Result<CommitReceipt, FileServiceError>
```

`CommitOperation` phải biểu diễn Modified/Created/Deleted với normalized path, base checksum nếu có, staged checksum và exact bytes cần ghi; không serialize raw bytes vào audit.

`CommitReceipt` tối thiểu chứa:

- transaction/commit id opaque;
- project id theo internal scope;
- generation;
- affected paths hoặc bounded path count;
- old/new checksum metadata theo policy;
- terminal state (`Committed`, `RolledBack`, `RecoveryRequired`);
- durable timestamp/version.

Không để caller tự chọn project/root/transaction id để bypass authorization.

### 4.2. State machine và manifest

Dùng state machine rõ:

```text
Prepared
  -> Publishing
  -> Committed
  -> RolledBack
  -> RecoveryRequired
```

Rules:

- Manifest được ghi durable trước publish, chỉ chứa metadata bounded, không chứa content.
- Manifest bind project/workspace/generation và tất cả affected normalized paths.
- Mỗi operation lưu old existence/checksum và expected new checksum.
- Temp/backup/manifest artifacts nằm trong vùng nội bộ project, không bị `code_grep`, watcher hoặc worker coi là source.
- `Prepared` chưa thay final path; chỉ `Committed` mới được coi disk revision mới.
- `RecoveryRequired` không được xóa manifest/backup hoặc clear workspace binding tự động.

### 4.3. Preflight và publish guards

Trước khi tạo manifest:

- kiểm tra Active/Committing, owner/project, TTL và generation;
- normalize + denylist + root/no-follow toàn bộ paths;
- Modified/Deleted current checksum == base checksum;
- Created path vắng mặt bằng kết quả filesystem `not found` tường minh;
- quota và operation count hợp lệ.

Tại publish, kiểm tra lại checksum/existence ngay trước từng replace/create/delete. Không dựa duy nhất vào preflight vì external writer có thể thay đổi disk giữa preflight và publish.

Nếu guard fail:

- không overwrite;
- không xóa ngoài staged set;
- chuyển `RolledBack` hoặc `RecoveryRequired` theo trạng thái thực tế;
- trả error category ổn định (`base_changed`, `created_path_exists`, `recovery_required`, `filesystem_unavailable`).

### 4.4. Rollback và restart recovery

Implement recovery manager qua FileService:

- fault giữa file thứ nhất và file thứ hai;
- fault khi replace/delete;
- fault sau publish cuối nhưng trước durable terminal marker;
- process restart ở `Prepared`, `Publishing`, `RecoveryRequired`;
- retry recovery không lặp hoặc đảo ngược thay đổi ngoài transaction.

Recovery phải so sánh checksum/existence thực tế với manifest trước khi hành động. Nếu disk đã bị external writer thay đổi, không cưỡng chế rollback; giữ `RecoveryRequired` và fail closed.

Sau recovery thành công:

- lưu terminal receipt;
- giải phóng temp/backup theo cleanup policy;
- chỉ sau đó cho phép workspace terminal và hậu xử lý tiếp.

---

## 5. P0 — Nối commit với CodeCache và IndexJobQueue

### 5.1. Ordering bắt buộc

```text
workspace immutable generation
  -> FileService durable commit receipt
  -> CodeCache.invalidate(project_id, affected_paths)
  -> IndexJobQueue::enqueue(project-scoped event per path)
  -> workspace terminal/overlay cleanup
  -> worker claim
  -> FileService read current revision
  -> index transaction commit
  -> publication
  -> code_search current revision
```

- Evict Modified, Created và Deleted path.
- `code_grep` đọc disk mới ngay sau durable commit, không cần CodeCache.
- `code_read` không trả sentinel cache cũ sau eviction.
- Nếu eviction/enqueue lỗi sau disk commit: trả `post_processing_pending`/recovery state, giữ commit receipt và retry metadata; không replay filesystem commit.
- Workspace cleanup không được xóa information cần cho retry.

### 5.2. Queue contract

Dùng `IndexJobQueue::enqueue` hiện có, không tự tạo SQL riêng trong MCP handler:

- bind `CodeIndexScope::Project(project_id)` hoặc abstraction tương đương;
- normalized path;
- event type chính xác (`created`, `modified`, `deleted`);
- source checksum của revision mới, hoặc `None` cho delete nếu contract hiện hành yêu cầu;
- kiểm tra result/error, không nuốt lỗi.

Queue dedup phải được kiểm chứng:

- cùng project/path có pending job → update event/checksum theo contract;
- project khác cùng path → job riêng;
- retry sau post-processing failure không tạo duplicate logical job;
- deleted event không bị một modified event cũ ghi đè sai.

### 5.3. Publication evidence

E2E phải ghi riêng các mốc:

1. Trước commit: `code_search` thấy committed revision cũ.
2. Sau stage: `code_search` không thấy staged bytes/symbol.
3. Sau durable disk commit, trước worker: `code_grep`/`code_read` thấy disk mới; `code_search` chưa claim index mới.
4. Sau queue enqueue: chỉ có durable job, chưa claim publication.
5. Sau worker index transaction commit: checksum/symbol mới xuất hiện.
6. Delete: file/symbol cũ biến mất khỏi current search sau publication.

Không insert code index/relation bằng direct SQL trong acceptance.

---

## 6. P1 — Hoàn thiện patch/diff và lifecycle còn thiếu

### `apply_patch`

- Chốt grammar Modify/Create/Delete, hunk header, context/add/delete lines.
- Validate toàn bộ paths/hunks trước khi publish generation mới.
- Overlap/context/quota failure phải rollback toàn bộ operation.
- Giữ base checksum gốc; test patch fail ở file cuối không làm đổi file trước trong overlay.
- Giới hạn patch bytes/files/hunks/lines và output.

### `edit_diff`

- Chốt bounded textual diff hiện tại hoặc nâng lên unified hunks.
- Base checksum mismatch phải trả conflict/stale rõ, không tạo diff từ revision sai.
- Sort deterministic, truncation chính xác, không log raw diff.

### TTL/reconnect/restart/concurrency

- TTL cho Active/Committing/RecoveryRequired.
- Restart scan manifests, không auto-commit RAM-only workspace.
- Reconnect chỉ reattach đúng project/owner/state/generation.
- Concurrent snapshot/read/grep thấy một generation.
- Concurrent commit/discard/mutation chỉ một transition thắng; không lock qua await.
- Cleanup orphan idempotent nhưng không xóa recovery artifacts đang cần.

---

## 7. Test plan Revision 7

### Unit

- Manifest bounds/redaction/serialization.
- State machine và generation ownership.
- Preflight/publish checksum/create-only guards.
- Fault transitions và recovery idempotency.
- Queue event type/checksum/project binding/dedup.
- Cache invalidation receipt/post-processing pending.
- TTL/reconnect/concurrency.

### Production integration

- Single-file Modified/Created/Deleted commit.
- Multi-file mixed commit success.
- Failure at second operation, rollback and restart recovery.
- External change during publish fails closed.
- Cache sentinel eviction after durable disk commit.
- Durable job creation, worker claim, index transaction, publication and search visibility.
- Project isolation for workspace/manifest/cache/job/index.

### MCP E2E

```text
bound session
  -> edit_begin
  -> code_search committed source
  -> write/edit/apply_patch/delete
  -> code_grep overlay
  -> code_read staged-symbol guard
  -> code_search unchanged
  -> edit_diff/status
  -> edit_commit
  -> assert durable receipt
  -> assert disk new view
  -> assert CodeCache invalidated
  -> assert durable IndexJobQueue jobs
  -> worker production path
  -> assert code_search updates only after publication
```

Thêm các nhánh:

- discard: disk/cache/job/index unchanged;
- preflight conflict: no disk change;
- publish fault: recovery state, no false success;
- restart recovery: idempotent terminal result;
- queue failure: disk committed nhưng post-processing pending, retry không commit lại.

Không dùng sleep làm bằng chứng duy nhất; polling phải bounded và dựa trên trạng thái/job/publication.

---

## 8. Validation và acceptance gate

Chạy target thực sự tồn tại, báo `not present`/`blocked` chính xác:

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

Sau targeted tests:

- full disposable-schema all-target regression;
- exact pass/fail/ignored/exit code;
- schema/process/fixture cleanup;
- local, subprocess, ignored, blocked và remote CI evidence tách riêng.

Targeted PASS không thay thế full acceptance.

---

## 9. Definition of Done Revision 7

Revision 7 chỉ được ghi **COMPLETED / ACCEPTED** khi:

1. FileService có durable manifest/prepare/publish/recovery boundary.
2. Multi-file success, failure ở giữa batch và restart recovery pass production path.
3. Modified/Created/Deleted checksum/create-only guards pass tại publish point.
4. CodeCache invalidation chỉ sau disk durable và không trả cache stale.
5. `IndexJobQueue::enqueue` được gọi đúng project/path/event/checksum và lỗi không bị nuốt.
6. Queue dedup/retry không tạo duplicate logical jobs.
7. Worker/index transaction/publication ordering pass; `code_search` chỉ thấy revision mới sau publication.
8. `apply_patch` all-or-nothing và `edit_diff` stale/truncation contract pass.
9. TTL/reconnect/restart/orphan/concurrency pass.
10. MCP discard/commit/conflict/failure/recovery E2E pass.
11. Phase 1–6 regression và full disposable all-target exit `0`; ignored tests tách riêng.
12. `report.md` được đọc/tóm tắt trước khi append Revision 7.

Thiếu durable recovery, queue/publication evidence, MCP failure E2E hoặc full aggregate exit `0` thì giữ **PARTIAL**.

---

## 10. Report workflow

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc toàn bộ report đến Revision 6.
2. Tóm tắt status, completed scope, validation, failures, ignored, blocked và boundary.
3. Chỉ append evidence Revision 7 cho FileService transaction/recovery, CodeCache, queue/index/publication, lifecycle và E2E.
4. Tách riêng disk durable receipt, cache eviction, durable job, worker transaction, publication và search visibility.
5. Không claim acceptance từ enqueue đơn lẻ, unit fixture hoặc targeted PASS.
6. Nếu full run exit khác `0`, ghi chính xác FAILED/BLOCKED.
7. Chỉ cập nhật aggregate sau khi report chi tiết đã ổn định.
