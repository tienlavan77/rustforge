# `code_grep` Phase 4 — Revision 9: Đóng acceptance queue receipts, full regression và publication evidence

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 8, `revision-8.md`, `revision-7.md`
> Trạng thái trước revision: **PARTIAL — durable journal và production edit lifecycle đã có targeted evidence; full all-target, queue crash-window evidence, clippy và remote CI còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành — không triển khai lại

Revision 1–7 đã cung cấp workspace project/session, immutable overlay, staged checksum, MCP edit surface, bounded patch/diff bước đầu, cache eviction và queue wiring nền tảng. Revision 6 vẫn fail-closed multi-file; Revision 7 nối queue nhưng receipt chưa durable và còn gửi checksum thiếu.

Revision 8 đã triển khai các phần P0 lớn:

- FileService workspace journal trong private `.forgerust/edit-transactions/<transaction-id>` với bounded preimage, fsync artifact/directory, state `Prepared`/`Publishing`/`Committed`/`RolledBack`/`RecoveryRequired` và restart recovery.
- Multi-file commit qua durable boundary, create-only/checksum/inode guards, cooperative disk gate và fail-closed với external revision không xác minh được.
- `EditWorkspace` candidate snapshot + generation CAS; `apply_patch` validate toàn batch; delete/recreate giữ base checksum.
- Strict patch parser và deterministic UTF-8-safe diff.
- Durable post-processing receipt; cache eviction trước queue; event/checksum/transaction-path key chính xác; retry không replay filesystem commit.
- MCP normalization/binding guards, duplicate workspace rejection và worker startup resume receipt.
- Migration cho immutable queue request key và production-path `edit_workspace` integration coverage.

### Validation đã có

- `cargo fmt --all`: PASS.
- `cargo check --all-targets`: PASS sau source changes cuối, exit 0; chỉ warnings đã ghi nhận.
- `git diff --check`: PASS.
- `workspace_transaction`: **8 passed / 0 failed / 0 ignored**, gồm mixed multi-file, fault points, restart recovery, external revision protection, cooperative gate và path/checksum guards.
- Owned disposable MariaDB targeted run:
  - `code_grep`: **11 passed / 0 failed / 0 ignored**;
  - `mcp_stdio`: **6 passed / 0 failed / 0 ignored**;
  - `edit_workspace`: **4 passed / 0 failed / 0 ignored**, gồm real stdio edit lifecycle.

### Gaps thực tế cần Revision 9 đóng

1. Full disposable `cargo test --all-targets --no-fail-fast -- --test-threads=1` đã bị stop do rebuild contention và **không có exit-0 evidence**. Không được gọi là PASS.
2. Chưa có bằng chứng MariaDB production đầy đủ cho per-path receipt acknowledgement trong các crash window: sau từng enqueue, sau worker claim, sau index transaction và trước/sau receipt acknowledgement.
3. Journal cleanup/receipt retention mới được mô tả bounded; cần chứng minh không xóa receipt/artifact còn nghĩa vụ retry, nhưng vẫn dọn terminal acknowledged journal và orphan an toàn.
4. Queue migration và `enqueue_receipt` cần chứng minh uniqueness/idempotency, project isolation, delete/recreate ordering, processing-job race và retry sau crash bằng DB thật; unit/mock không đủ.
5. Worker/index publication chain tới `code_search` chưa có evidence đầy đủ trong Revision 8 report. Durable job không đồng nghĩa index transaction, graph publication hay search visibility.
6. Cooperative disk gate chỉ bảo vệ ForgeRust readers/writers; external writers vẫn cần test checksum/inode conflict và recovery fail-closed. Không claim OS-wide atomicity.
7. Chưa có kết quả clippy policy review, remote CI evidence, hoặc kết luận target nào absent/blocked trong full matrix.
8. Cần rà soát report/source consistency sau final changes; không append acceptance từ checksum/index evidence cũ hoặc từ targeted run trước source change cuối.

Revision 9 chỉ đóng acceptance bằng evidence mới. Không triển khai lại durable journal đã có, không hạ guard, không biến full run bị stop thành PASS, và không mở rộng `code_read` thành `file_read`.

---

## 2. P0 — Chứng minh durable receipt theo từng path và mọi crash window

### 2.1. Contract receipt phải rõ

Giữ một transaction receipt tổng và nghĩa vụ post-processing bounded, nhưng trạng thái phải phân biệt được cho từng affected path:

```text
DiskCommitted
  -> CacheInvalidated
  -> QueuePersisted
  -> WorkerClaimed
  -> IndexCommitted
  -> Published
  -> ReceiptAcknowledged
```

- Receipt bind trusted `project_id`, opaque transaction ID, workspace ID, generation, normalized path, operation/event, old/new existence/checksum và queue request key.
- Không ghi raw staged bytes, patch, diff, secret path hoặc absolute root.
- `ReceiptAcknowledged` chỉ sau khi mọi path đã đạt terminal policy tương ứng. Nếu policy cho phép partial post-processing, trạng thái từng path phải giữ lại để retry; không dùng một transaction-level boolean để che mất path chưa enqueue.
- Crash sau disk commit nhưng trước cache eviction, sau cache eviction trước queue insert, sau queue insert trước receipt update, sau worker claim hoặc sau index commit phải resume đúng bước. Retry không gọi lại filesystem publish.
- Nếu cache invalidation itself không durable, receipt phải coi cache là pending và retry eviction idempotent; không báo fully terminal chỉ vì disk đã commit.

### 2.2. Acceptance tests production boundary

Bổ sung test-only fault seam tại receipt coordinator/worker boundary, không bypass FileService hoặc seed index bằng SQL:

1. Commit mixed Modified/Created/Deleted.
2. Fault sau từng post-processing milestone.
3. Restart worker/application.
4. Resume receipt.
5. Assert exact disk bytes/existence vẫn chỉ là một filesystem commit.
6. Assert mỗi path có đúng một logical queue obligation và checksum mới.
7. Assert receipt chỉ acknowledged sau index/publication contract đã pass.

Test retry twice and concurrent resume; mọi lần phải idempotent và bounded. Test một path queue lỗi trong batch để các path đã enqueue không bị duplicate, path lỗi vẫn pending, và response không claim toàn batch complete.

---

## 3. P0 — Đóng queue race, idempotency và event ordering bằng MariaDB thật

Dùng production `IndexJobQueue::enqueue_receipt` và schema migration, không thêm SQL riêng vào MCP handler.

### Bắt buộc kiểm chứng

- Unique request key bind project + transaction + normalized path + published revision/checksum; không dùng chỉ path nếu điều đó làm hai revision hợp lệ bị coalesced sai.
- Hai enqueue đồng thời cho cùng receipt/path trả cùng logical obligation và không tạo duplicate.
- Worker đã claim revision A (`processing`), commit revision B; B vẫn tạo successor obligation durable, không bị update rỗng vào job A rồi trả ID thành công.
- Retry B khi B đã `pending`, `processing`, `failed` hoặc `completed` phải theo contract rõ; không reset job đang xử lý theo cách làm mất A hoặc B.
- `modified → delete`, `delete → recreate`, watcher event cũ đến trễ và same checksum/new transaction phải có semantics được ghi rõ. Same bytes không đồng nghĩa cùng revision nếu contract cần publication event mới.
- Project A/B cùng normalized path có job và receipt độc lập.
- Database error, deadlock/lock contention và process exit giữa INSERT/ack phải trả failed/pending đúng; không nuốt lỗi và không báo current search.

Ghi evidence gồm row identity, project scope, event, source checksum, request key, status transition và bounded retry count; không ghi raw content. Nếu queue contract hiện hành không đủ biểu diễn successor khi job `processing`, sửa contract/migration trước acceptance, không làm test yếu hơn.

---

## 4. P0 — Hoàn thiện worker/index/publication/search evidence

Tạo production E2E trên owned disposable schema và fixture qua FileService:

```text
committed old revision
  -> stage overlay
  -> code_search vẫn old / không thấy staged
  -> durable disk commit
  -> code_grep disk mới; code_read không áp stale span
  -> cache invalidated
  -> durable queue receipt
  -> worker claim
  -> FileService read current checksum
  -> index transaction commit
  -> graph/reconciliation publication
  -> code_search thấy new revision
```

- Tách log/assertion cho worker claim, index transaction commit, publication version và search response. Queue row hoặc file row không phải publication evidence.
- Worker phải revalidate current checksum/project/path trước index commit; job cũ không được publish sau revision mới nếu publication guard loại stale work.
- Delete phải chứng minh file/symbol và current relations cũ biến mất sau publication; không chỉ chứng minh disk file không còn.
- Nếu index refresh bất đồng bộ, polling bounded theo status/version/checksum; không dùng sleep đơn độc. `stale_index`/not-found trước publication là kết quả hợp lệ theo contract, nhưng không được trả committed span trên bytes mới.
- Không direct insert `code_index_*`, relation hoặc publication row trong acceptance. Chỉ fixture setup qua production project/FileService/watcher/job path.
- Kiểm tra watcher không enqueue/private journal artifacts và worker không index `.forgerust/edit-transactions`.

---

## 5. P1 — Journal retention, orphan cleanup và external writer boundary

### Journal/receipt cleanup

- Terminal `Committed`/`RolledBack` journal chỉ cleanup sau receipt acknowledgement và bounded retention policy.
- `Prepared`, `Publishing`, `RecoveryRequired` hoặc receipt có path pending không được orphan cleanup xóa.
- Restart scan phải phân biệt transaction của project hiện tại, malformed/foreign metadata, expired RAM workspace và durable recovery obligation.
- Cleanup retry/idempotency phải test khi delete artifact fail, process chết giữa cleanup và receipt update, và journal đã bị external change.
- Recovery artifact tuyệt đối không vào `code_grep`, `code_read`, watcher traversal, worker source scan hoặc normal project listing.

### External writer limitation

- Test external modification/create/delete/rename giữa preflight và publish, giữa publish và rollback, và sau journal state marker.
- Nếu checksum/inode không khớp manifest: giữ `RecoveryRequired`, không force rollback, không overwrite external bytes và không trả success.
- Document rõ cooperative disk gate không phải OS-wide lock và không claim atomic multi-file visibility cho external readers.
- Test ForgeRust reader/writer gate vẫn thấy state hợp lệ theo contract trong `Publishing`/recovery; không index partial batch.

---

## 6. P1 — Lifecycle, MCP boundary và regression consistency

- Giữ edit tools bound trusted stdio session; không nhận caller `project_id`, root, workspace ID hoặc transaction ID để bypass scope.
- Test duplicate `edit_begin`, reconnect, expiry-vs-commit, discard-vs-commit và two sessions/two projects. Không auto-reattach RAM-only workspace.
- `code_read` vẫn symbol-only; normalized staged path guard phải fail closed và không dùng committed span trên staged checksum. Không thêm range arguments trong Revision 9.
- `code_grep` tiếp tục `EditOverlay > Disk`, không đọc/ghi/evict `CodeCache`; test disk-only sau commit và overlay trước commit.
- `apply_patch` candidate generation, `edit_diff` UTF-8/truncation/conflict semantics và audit redaction phải giữ evidence Revision 8; chỉ sửa nếu regression test chỉ ra lỗi.
- So khớp migration/schema/production source với report sau final edit. Re-search bằng `code_search`, rồi `code_read` checksum cho receipt coordinator, queue, worker claim/publication, MCP commit và tests; stale index phải được chờ refresh và ghi nhận.

---

## 7. Validation và acceptance gate Revision 9

### Targeted validation

Chạy các target thực sự tồn tại, ghi `not present`/`blocked` chính xác:

```text
cargo fmt --all --check
cargo check --all-targets
cargo clippy --lib --tests -- -D warnings   # nếu repository policy cho phép; nếu không, ghi rõ policy/result
cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_grep --test mcp_stdio --test edit_workspace --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Báo riêng passed/failed/ignored, local in-process, subprocess, owned MariaDB, blocked và absent. Không dùng test cũ trước source change cuối làm evidence mới.

### Full disposable regression

- Tạo schema disposable được sở hữu bởi harness, chạy serial:

```text
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

- Không dừng run vì contention mà không ghi FAILED/NOT VERIFIED. Nếu rebuild contention gây nhiễu, chuẩn bị build trước rồi chạy test trong schema disposable mới; ghi command, commit SHA, environment, start/end, exit code và cleanup.
- Xác nhận migration apply/rollback, schema/process/fixture cleanup và không để receipt/journal test artifacts ngoài scope.
- Remote CI là evidence riêng; không thay bằng local PASS. Ghi exact SHA/run URL hoặc `not available`.

### Definition of Done

Revision 9 chỉ có thể ghi **COMPLETED / ACCEPTED** khi:

1. Per-path durable receipt/retry state pass mọi crash window và retry không replay filesystem.
2. Queue request key, project scope, checksum/event, processing successor và dedup/retry pass MariaDB production path.
3. Worker claim → index transaction → graph/publication → `code_search` visibility có evidence tách biệt, gồm delete và stale-job protection.
4. Journal retention/orphan cleanup không xóa recovery obligation và artifacts không bị source pipeline index.
5. External writer conflict giữ `RecoveryRequired`/fail-closed; cooperative gate limitation được ghi chính xác.
6. MCP commit/discard/conflict/failure/restart E2E pass trên owned disposable schema.
7. Targeted suites, clippy policy và full disposable all-target regression sau final source changes đều có exit 0; ignored tests tách riêng.
8. Remote CI evidence có hoặc được ghi rõ unavailable; không claim acceptance từ local targeted PASS.
9. `report.md` được đọc và tóm tắt trước khi append Revision 9; aggregate chỉ cập nhật sau report chi tiết ổn định.

Thiếu bất kỳ mục P0, full all-target exit 0, hoặc publication evidence thì giữ **PARTIAL**.
