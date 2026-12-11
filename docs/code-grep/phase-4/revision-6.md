# `code_grep` Phase 4 — Revision 6: Durable Commit, Recovery và Worker Publication

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md`, `revision-5.md`, `revision-4.md`, `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`
> Trạng thái trước revision: **PARTIAL — patch/diff và CodeCache eviction đã có; multi-file recovery, worker publication và full production acceptance còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành — không triển khai lại

Revision 1–2 đã tạo `EditWorkspace`, immutable overlay snapshot và `code_read` domain overlay với precedence:

```text
EditOverlay > CodeCache > FileService
```

Revision 3 đã tạo MCP registry/schema/session surface cho chín edit tools.

Revision 4 đã thêm:

- `base_sha256` cho `Deleted`;
- `edit_file` production mutation;
- checksum preflight cho Modified/Created/Deleted;
- MCP `edit_file` và `edit_commit` dispatch cơ bản.

Revision 5 đã thêm:

- bounded `apply_patch` staging và rollback map trong memory khi operation lỗi;
- MCP `apply_patch` dispatch;
- bounded deterministic textual `edit_diff`;
- post-commit `CodeCache` eviction theo `(project_id, path)`.

Validation gần nhất được report:

- `cargo fmt --all`: **PASS**;
- `cargo check --all-targets`: **PASS**;
- `code_grep` integration: **11 passed / 0 failed / 0 ignored**;
- `edit_overlay` unit: **3 passed / 0 failed / 0 ignored**;
- `git diff --check`: **PASS**.

### Gaps còn lại

1. `edit_commit` vẫn ghi nhiều file tuần tự, không có durable rollback manifest hoặc restart recovery. Lỗi file sau có thể để file trước đã thay đổi.
2. `apply_patch` chưa có đầy đủ grammar hunk/create/delete, overlap/context matrix và production acceptance toàn diện.
3. `edit_diff` hiện là line-prefix textual representation, chưa có unified hunk engine và base-conflict classification đầy đủ.
4. MCP `code_read` vẫn symbol-only với staged-symbol fail-closed guard; đây là giới hạn cần ghi rõ, không tự tuyên bố đã có file-range read qua MCP.
5. Chưa có worker enqueue/durable job evidence/index publication ordering.
6. Chưa có TTL, reconnect, restart/orphan cleanup, audit metrics và concurrency coverage đầy đủ.
7. Chưa chạy MCP E2E hoặc disposable all-target regression; Phase 4 vẫn **PARTIAL**.

Revision 6 tập trung vào tính bền vững của commit và chuỗi publication. Không mở rộng phạm vi sang `file_read`; không thay đổi semantics `code_grep` không chạm `CodeCache`.

---

## 2. Mục tiêu Revision 6

1. Thiết kế và implement durable multi-file commit boundary qua `FileService`.
2. Bảo đảm lỗi giữa commit không tạo partial success không thể khôi phục.
3. Thêm manifest/recovery state bounded, restart recovery và retry idempotent.
4. Hoàn thiện create-only/checksum guards cho Modified/Created/Deleted tại điểm write/delete.
5. Nối durable worker enqueue sau disk commit và chứng minh publication ordering tới `code_search`.
6. Bổ sung production fault-injection và MCP E2E evidence.
7. Giữ trạng thái **PARTIAL** nếu thiếu rollback/recovery, worker publication hoặc full aggregate exit `0`.

---

## 3. Invariants bắt buộc

- `project_id` và workspace ownership lấy từ trusted server-side session.
- Mọi filesystem operation, checksum, temp file, rename, delete và recovery artifact qua `FileService`/path policy.
- Không direct `std::fs` trong MCP handler hoặc live acceptance test.
- Hard denylist áp dụng cho staged path, temp/recovery path, commit và cleanup.
- Không ghi CodeCache trước disk commit durable; `code_grep` không dùng CodeCache.
- Không publish staged bytes vào committed `code_search` index trước worker/index transaction commit.
- Không overwrite external changes khi base checksum không khớp.
- Không biến lỗi permission/I/O thành `Created path absent`.
- Không claim atomic multi-file visibility nếu implementation chỉ atomic từng file.
- Worker job chỉ hoàn tất sau indexing transaction commit; lỗi phải chuyển failed/retry.
- Recovery/retry/cleanup bounded và idempotent.
- Audit/error không log content, patch, diff, secret path hoặc staged bytes.

---

## 4. P0 — Durable multi-file commit boundary

### 4.1. Commit state machine

Mở rộng state transition rõ ràng:

```text
Active
  -> Committing
  -> Committed

Committing
  -> RecoveryRequired
  -> Failed
  -> Aborted (chỉ khi policy cho phép và không còn durable transaction)
```

Rules:

- Chụp immutable workspace generation và chuyển `Active -> Committing` atomically dưới lock.
- Mutation, discard và commit thứ hai bị reject khi đang Committing.
- Empty workspace là terminal no-op có audit/status rõ; không để binding trỏ vào workspace đã đóng.
- Chỉ clear session binding sau terminal success hoặc recovery ownership đã được chuyển sang manager bền vững.
- Không xóa overlay/memory state nếu commit chưa durable hoặc cần recovery.

### 4.2. Preflight đầy đủ

Trước khi tạo publish manifest hoặc ghi final path:

- xác minh project/workspace/state/TTL;
- normalize mọi path và chạy hard denylist/no-follow/root checks;
- Modified current checksum == `base_sha256`;
- Deleted current checksum == `base_sha256`;
- Created có kết quả `not found` tường minh và create-only guard;
- quota/file count/total bytes hợp lệ;
- không duplicate path hoặc conflicting operation;
- temp/manifest/recovery path không bị caller truy cập qua `code_grep`, `code_read`, watcher hoặc worker.

Một lỗi preflight không được đổi disk. Giữ entries để caller có thể inspect/discard; trả category ổn định (`base_changed`, `created_path_exists`, `filesystem_unavailable`, `workspace_expired`, …).

### 4.3. Prepare/publish/recover

Implement boundary production trong `FileService`, không dồn logic vào MCP adapter:

1. **Prepare:** tạo temp bytes và backup evidence trong project-confined private area; fsync/validate bounded artifacts.
2. **Manifest:** ghi transaction id, project/workspace identity đã redacted, generation, affected normalized paths, old/new checksums, operation type và state. Không ghi content.
3. **Publish:** áp dụng create/replace/delete theo manifest với checksum/create-only guards tại điểm operation.
4. **Durability:** chỉ đánh dấu disk commit durable sau điều kiện platform contract đã quy định.
5. **Finalize:** lưu terminal receipt; sau đó mới invalidate CodeCache, đóng overlay và enqueue worker.
6. **Recover:** khi process restart hoặc lỗi giữa publish, đọc manifest qua recovery manager, kiểm tra checksum từng path, rollback/reapply theo state machine; không overwrite thay đổi bên ngoài.

Phải phân biệt rõ:

```text
prepared
publishing
rolled_back
recovered
recovery_required
committed
```

Nếu rollback không thể xác minh an toàn, giữ `RecoveryRequired` và fail closed; không trả success và không tự xóa backup/manifest.

### 4.4. Failure injection bắt buộc

Dùng test-only fault seam tại `FileService` commit boundary, không sửa production semantics để làm test xanh:

- fail khi prepare temp file;
- fail trước publish;
- fail ở file thứ hai sau file thứ nhất đã publish;
- fail delete;
- fail rename/replace;
- fail durability marker;
- process/restart recovery sau từng state;
- fail CodeCache invalidation;
- fail worker enqueue.

Assert mỗi case:

- exact disk existence/bytes/checksum;
- workspace state và session binding;
- manifest/recovery state;
- không có commit giả;
- không có file ngoài staged set bị thay đổi;
- retry bounded/idempotent;
- không enqueue/index trước disk durable.

---

## 5. P0 — Cache invalidation và worker/index publication

### 5.1. Ordering bắt buộc

```text
immutable snapshot + preflight
  -> durable FileService commit
  -> CodeCache.invalidate(project_id, affected_paths)
  -> durable worker job enqueue
  -> workspace terminal/overlay cleanup theo recovery policy
  -> worker claim
  -> FileService read revision mới
  -> index transaction commit
  -> publication
  -> code_search thấy revision mới
```

- Invalidate cả Modified, Created và Deleted.
- `code_grep` đọc disk mới trực tiếp, không cần CodeCache.
- `code_read` không trả cache cũ sau invalidation; test sentinel entry trước/sau commit.
- Enqueue phải là durable job qua pipeline hiện hành, không chỉ gửi in-memory event.
- Worker không index temp/backup/recovery artifacts.
- Worker completion chỉ sau index transaction commit; enqueue thành công không đồng nghĩa search đã cập nhật.
- Nếu invalidation hoặc enqueue thất bại sau disk commit, trả `committed_post_processing_pending`/recovery category rõ và giữ receipt để retry idempotent.

### 5.2. Search publication checks

Production E2E phải chứng minh theo từng mốc:

1. Trước commit: `code_search` vẫn thấy committed revision cũ.
2. Sau staged mutation: `code_search` không thấy staged symbol/content.
3. Sau disk commit nhưng trước worker: `code_grep`/`code_read` disk view mới; `code_search` chưa claim symbol mới.
4. Sau worker/index transaction: checksum/symbol mới xuất hiện trong `code_search`.
5. Delete: `code_search` loại file/symbol cũ sau publication, không trả stale current relation.

Không insert `code_index_*` hoặc relation bằng direct SQL trong test acceptance.

---

## 6. P1 — Hoàn thiện patch/diff contract

### `apply_patch`

- Chốt grammar: Modify/Create/Delete, file headers, hunk headers, context, add/delete lines.
- Bounded patch bytes, files, hunks, lines và nesting.
- Validate toàn bộ paths trước apply.
- Apply trên temporary workspace generation; lỗi một hunk rollback toàn bộ operation.
- Bảo toàn base checksum gốc và `Deleted { base_sha256 }`.
- Test context mismatch, overlapping hunks, duplicate file, create-existing, delete-created, patch quota và concurrent generation change.

### `edit_diff`

- Nêu rõ textual diff hiện tại là contract tạm hay thay bằng unified hunks.
- Nếu thay bằng unified hunks: base bytes phải đúng checksum; stale base trả conflict rõ.
- Output sort deterministic, bounded theo file/hunk/line/bytes và `truncated` chính xác.
- Không audit/log raw diff; không mutate workspace, cache hoặc worker queue.

Không dùng diff/patch subprocess.

---

## 7. P1 — TTL, reconnect, restart và concurrency

Implement/test:

- TTL Active/Committing/RecoveryRequired với cleanup policy rõ.
- Restart scan recovery manifests; không auto-commit RAM-only workspace.
- Reconnect chỉ reattach workspace còn đúng project/owner/TTL/state.
- Concurrent snapshot/read/grep thấy một immutable generation.
- Concurrent mutation/commit/discard có một transition thắng, không deadlock và không lock qua await.
- Cleanup orphan retry/idempotency, không xóa recovery artifact đang được dùng.
- Metrics bounded cho Active/Committing/Committed/Failed/RecoveryRequired/Expired.

---

## 8. MCP contract và scope lock

- Giữ edit tools bound stdio only, không nhận project/root/workspace override.
- `edit_file`, `apply_patch`, `edit_commit` phải dispatch production path; không trả `*_not_implemented` khi đã claim complete.
- `edit_diff` trả contract đã implement, có truncation/error rõ.
- `code_read` MCP hiện vẫn symbol-oriented; không tuyên bố file-range `Read`/`sed` capability trước khi tool `file_read` được triển khai riêng.
- `code_read` staged symbol guard không được fallback disk hoặc dùng committed span sai.
- Error mapping phải phân biệt validation, conflict, recovery, filesystem và post-processing pending mà không leak path/content.

---

## 9. Test matrix Revision 6

### Unit

- Commit state machine/generation/exclusive ownership.
- Create-only/checksum guards và error classification.
- Manifest serialization/redaction/bounds.
- Prepare/publish/rollback/recovery transitions.
- Fault injection từng publish step và idempotent retry.
- Cache invalidation receipt và worker enqueue state.
- Patch grammar/overlap/context/atomic workspace operation.
- Diff stale-base/truncation/deterministic ordering.
- TTL/reconnect/restart/concurrency.

### Production integration

- Multi-file Modified/Created/Deleted successful commit.
- Failure at second file leaves exact expected recovery state, không success giả.
- Restart recovery production path.
- CodeCache sentinel invalidation sau disk durable.
- Durable worker job, claim, index transaction, publication và search visibility.
- Delete publication không trả stale file/symbol.
- Project A/B isolation cho workspace, manifest, cache, worker và search.

### MCP E2E

```text
bound session
  -> edit_begin
  -> code_search committed view
  -> write/edit/apply_patch/delete
  -> code_grep overlay
  -> code_read staged symbol guard
  -> code_search unchanged
  -> edit_diff/status
  -> edit_commit
  -> assert disk durable
  -> assert CodeCache invalidated
  -> assert durable worker job
  -> assert code_search changes only after publication
```

Thêm nhánh discard và nhánh failure/recovery. Không dùng sleep làm bằng chứng duy nhất; dùng trạng thái/job/publication polling bounded và điều kiện xác định.

---

## 10. Validation và acceptance gate

Chạy target thực sự tồn tại, ghi target absent/blocked rõ ràng:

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

- full disposable-schema all-target regression;
- exact passed/failed/ignored/exit code;
- schema/process/fixture cleanup;
- local, subprocess, ignored, blocked và remote CI evidence tách riêng.

Không cộng targeted PASS thành full PASS.

---

## 11. Definition of Done Revision 6

Revision 6 chỉ được ghi **COMPLETED / ACCEPTED** khi:

1. Multi-file commit có durable prepare/publish/recovery boundary qua FileService.
2. Fault injection ở file giữa batch và restart recovery chứng minh không partial success không được quản lý.
3. Modified/Created/Deleted checksum/create-only guards pass tại điểm commit.
4. CodeCache invalidation chỉ sau disk durable và không trả sentinel stale.
5. Durable worker enqueue, index transaction, publication và `code_search` visibility ordering pass.
6. `apply_patch` grammar/overlap/context và all-or-nothing production path pass.
7. `edit_diff` contract bounded, deterministic, stale-base aware và không leak audit.
8. TTL/reconnect/restart/orphan cleanup/concurrency pass.
9. MCP discard/commit/failure recovery E2E pass; `code_read` không claim file-range capability ngoài contract.
10. Phase 1–5 regression và full disposable all-target exit `0`; ignored tests tách riêng.
11. `report.md` được đọc, tóm tắt trước khi append Revision 6 và evidence mới không lặp lịch sử.

Nếu thiếu durable recovery, worker/publication evidence, MCP failure E2E hoặc full aggregate exit `0`, giữ **PARTIAL**.

---

## 12. Report workflow

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc toàn bộ report đến Revision 5.
2. Tóm tắt status, completed scope, validation, failures, ignored, blocked và boundary.
3. Chỉ append evidence Revision 6 cho commit/recovery, cache, worker/index, patch/diff, TTL/concurrency và E2E.
4. Tách disk durable, cache invalidation, durable job, worker transaction, publication và search visibility thành các mốc riêng.
5. Không claim acceptance từ unit fixture, targeted tests hoặc enqueue đơn lẻ.
6. Nếu aggregate exit khác `0`, ghi chính xác FAILED/BLOCKED.
7. Chỉ cập nhật aggregate `docs/code-grep/report.md` sau khi report chi tiết đã ổn định.
