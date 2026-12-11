# `code_grep` Phase 4 — Revision 10: Final post-change acceptance, queue/publication audit và đóng Phase 4

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md` đến Revision 9, `revision-9.md`, `revision-8.md`
> Trạng thái trước revision: **PARTIAL — implementation và targeted evidence nền tảng đã có; final post-change validation, full all-target exit 0 và publication evidence còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã có, không triển khai lại

Revision 1–8 đã tạo workspace/session boundary, immutable overlay, staged checksum, MCP edit lifecycle, bounded patch/diff, durable FileService journal, multi-file publish/recovery, generation CAS, cache invalidation và receipt-based queue dispatch.

Revision 9 tiếp tục thêm:

- `CommittedPath.acknowledged` theo từng path, tách khỏi `queued`.
- `acknowledge_workspace_job` và `acknowledge_workspace_publication`.
- Retention chỉ xóa terminal acknowledged journals; restart giữ lại path còn recoverable.
- Request key SHA-256 bounded từ transaction, normalized path, event và published checksum; project scope vẫn nằm trong DB uniqueness key.
- MariaDB test cho concurrent same-receipt insertion, project isolation, partial-batch queue failure, retention/orphan cleanup và publication checksum trước acknowledgement.

### Evidence đã ghi nhưng chưa đủ để nghiệm thu

- `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check` PASS sau source changes cuối.
- Targeted disposable run **trước** các thay đổi retention/partial-batch cuối: `edit_workspace` 4/4, `code_grep` 11/11, `mcp_stdio` 6/6. Đây là historical evidence, không phải final post-change evidence.
- Queue concurrency test cũng chạy trước thay đổi cuối và không chứng minh toàn bộ receipt/retention contract.
- `workspace_transaction` run sau thay đổi cuối bị interrupt bởi competing Cargo build; không có exit code hợp lệ.
- `cargo clippy --lib --tests -- -D warnings` chưa có exit 0; warnings repository policy chưa được phân loại/resolved.
- Full owned-schema `cargo test --all-targets --no-fail-fast -- --test-threads=1` bị dừng bởi concurrent rebuild contention; **NOT VERIFIED**, không phải PASS.
- Remote CI chưa có evidence.

### Gaps Revision 10 phải đóng

1. Chạy lại toàn bộ targeted suites **sau source change cuối**, trong môi trường không có Cargo build/test khác chạy song song.
2. Giải quyết hoặc ghi chính xác clippy policy; không dùng `-D warnings` để che warning, cũng không tự ý xóa `#[ignore]` hay sửa warning unrelated mà không phân loại.
3. Chạy một full disposable all-target regression serial sau khi artifacts đã build xong; phải có exit code hợp lệ và cleanup.
4. Chứng minh end-to-end queue → worker → index transaction → publication → `code_search`, gồm delete, stale worker và per-path acknowledgement. Nếu test hiện có chỉ kiểm tra DB/file row thì bổ sung production-path evidence.
5. Audit final source/report consistency bằng `code_search` → `code_read` checksum cho receipt coordinator, queue, worker/publication, MCP commit và tests. Không dùng index checksum cũ hoặc run trước source change cuối làm bằng chứng mới.
6. Nếu rerun phát hiện defect, sửa tối thiểu trong production boundary rồi chạy lại toàn bộ affected suite. Nếu không có defect nhưng CI/full run bị blocked, giữ PARTIAL và ghi BLOCKED chính xác.

Revision 10 là acceptance closure revision, không mở thêm file-range `code_read`, không thay đổi quyết định `code_grep` không dùng `CodeCache`, không nới scope caller và không bỏ durable recovery guard.

---

## 2. P0 — Final post-change targeted validation

### 2.1. Chuẩn bị môi trường chạy

- Dừng mọi Cargo process/build/test cạnh tranh trước khi chạy.
- Build/compile trước nếu cần, sau đó tạo **owned disposable MariaDB schema mới** cho final run. Không reuse schema có receipt, journal, queue job, index hoặc publication state từ run trước.
- Ghi commit SHA/worktree status, Rust/Cargo version, DB URL đã redacted, schema identity, start/end time và cleanup result. Không ghi credential, raw staged bytes, patch/diff hoặc absolute secret path.
- Nếu harness không có target nào được liệt kê, ghi `not present` hoặc `blocked`, không thay bằng lệnh tương tự rồi claim target đã pass.

### 2.2. Chạy lại sau source change cuối

Chạy serial, không `--nocapture` bắt buộc nếu output có thể chứa content nhạy cảm; nếu dùng thì kiểm tra redaction:

```text
cargo fmt --all --check
cargo check --all-targets
git diff --check
cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_grep --test mcp_stdio --test edit_workspace --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
```

- Báo từng target, passed/failed/ignored và exit code; không gộp thành một PASS nếu một target failed/blocked.
- Bao gồm tests mới của Revision 9: concurrent receipt insertion, two-project isolation, partial-batch failure, acknowledgement/publication checksum, retention terminal cleanup và orphan recovery.
- Kiểm tra `workspace_transaction` sau final source changes, không tham chiếu kết quả Revision 8 lịch sử để đóng gate.
- Nếu `cargo test` lại bị contention, không dừng rồi ghi PASS. Chờ process cạnh tranh kết thúc hoặc chuẩn bị artifacts trước; nếu vẫn không thể hoàn thành, ghi `BLOCKED/NOT VERIFIED`.

---

## 3. P0 — Clippy và warning policy

- Chạy đúng policy repository sau khi targeted source/test đã ổn định:

```text
cargo clippy --lib --tests -- -D warnings
```

- Phân loại mỗi warning là:
  - lỗi do Revision 8/9/10;
  - warning pre-existing nhưng policy hiện tại cho phép;
  - warning pre-existing nhưng `-D warnings` làm command fail;
  - target/dependency/generated code ngoài scope.
- Nếu policy yêu cầu exit 0, sửa warning tối thiểu và đúng boundary, sau đó rerun format/check/tests bị ảnh hưởng. Không suppress rộng bằng `allow`, không đổi semantics, không xóa test để làm xanh.
- Nếu repository policy không yêu cầu `-D warnings`, chạy command policy thực tế, ghi rõ command/exit code và giải thích vì sao command strict chỉ là diagnostic. Không gọi strict clippy là PASS nếu exit khác 0.
- Report phải tách `warnings`, `ignored tests`, `blocked` và `failed`; warning không tự động là failure nhưng strict command exit khác 0 phải được ghi chính xác.

---

## 4. P0 — Full disposable all-target regression

Sau khi build artifacts đã sẵn sàng và targeted tests pass:

```text
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Yêu cầu:

- Chạy với owned disposable schema mới và fixture root mới.
- Không có Cargo build/test process khác chạy đồng thời.
- Ghi exact command, commit SHA, environment, schema setup/migration result, passed/failed/ignored counts, exit code, cleanup và thời điểm chạy.
- Nếu test cần nhiều process/stdio worker, vẫn dùng schema/project scope tách biệt và xác nhận process cleanup; `--test-threads=1` không đồng nghĩa toàn hệ thống chỉ có một process.
- Nếu full run fail, giữ Phase 4 PARTIAL, ghi test name, production boundary, reproducible failure và không lấy targeted PASS để thay thế.
- Nếu run bị interrupted, timeout, MariaDB unavailable, migration blocked hoặc rebuild contention, ghi `NOT VERIFIED/BLOCKED` cùng nguyên nhân; không ghi exit 0 giả định.
- Sau full run, kiểm tra schema/journal/receipt/fixture cleanup qua production cleanup boundary và harness evidence. Không tự xóa bằng direct filesystem/SQL để che leak.

---

## 5. P0 — Production publication evidence cần bổ sung hoặc xác nhận

Final E2E phải tách các mốc sau, dùng trạng thái thật thay vì sleep:

```text
old committed search
  -> staged overlay (search unchanged)
  -> durable FileService commit
  -> CodeCache invalidated
  -> per-path receipt queued with exact checksum/event
  -> worker claim
  -> FileService current read/checksum validation
  -> index transaction commit
  -> reconciliation/graph publication
  -> code_search current revision
  -> per-path acknowledgement
  -> terminal journal retention cleanup
```

### Bắt buộc kiểm tra

- Modified/Created/Deleted mixed batch: mỗi path có event, checksum và request key đúng; disk chỉ publish một lần.
- Queue row không được coi là worker publication. Ghi riêng `pending/processing/completed`, index transaction commit, publication version/checksum và search result.
- Worker claim revision A rồi commit revision B: A không được overwrite B; B phải có successor obligation và chỉ B current sau publication.
- Delete: disk absence, queue delete event, index removal, stale symbol/relation exclusion và `code_search` absence phải được kiểm chứng riêng.
- Acknowledgement chỉ xảy ra khi current indexed checksum/publication state thỏa contract. Queue completed hoặc file row tồn tại một mình không đủ.
- Crash/fault sau từng receipt milestone: restart phải resume đúng path, không replay filesystem publish, không duplicate logical queue job và không xóa journal pending.
- `code_grep` sau disk commit đọc disk mới mà không chạm `CodeCache`; overlay trước commit không đi vào committed search/index.
- Journal artifacts không bị watcher, worker source traversal, `code_grep` hoặc `code_read` coi là source.
- Không direct insert `code_index_*`, relation hoặc publication record trong acceptance; setup và mutation đi qua production FileService/watcher/worker path.

Nếu worker/publication target không tồn tại trong repository, ghi `not present` và giữ Phase 4 PARTIAL; không thay bằng unit fixture rồi claim full chain.

---

## 6. P1 — Review cuối cho retention, isolation và security boundary

- Receipt/journal terminal cleanup chỉ sau acknowledgement; `Prepared`, `Publishing`, `RecoveryRequired` hoặc path pending không bị orphan cleanup xóa.
- Retry cleanup idempotent khi process chết giữa delete và acknowledgement; external modification của journal/artifact phải fail closed.
- DB uniqueness/request key luôn bind `project_id`; Project A/B cùng path không dùng chung receipt/job/acknowledgement.
- Caller không thể chọn project/root/workspace/transaction ID; active workspace duy nhất theo trusted session.
- Normalize path trước overlay lookup, receipt identity, cache key, queue path và publication query.
- No-follow/root confinement/hard denylist áp dụng cho source, journal, backup, temp và cleanup paths.
- Error/audit không leak raw content, patch, diff, secret path, absolute root, credential hoặc staged bytes.
- Cooperative disk gate chỉ là ForgeRust reader/writer coordination; external readers/writers không được mô tả như OS-wide atomic multi-file visibility. Checksum/inode conflict phải giữ `RecoveryRequired` và không overwrite.
- `code_read` vẫn symbol-only; không thêm `start_line`/`end_line` trong Revision 10. `file_read` vẫn workstream riêng.

---

## 7. Quy trình cập nhật report và Definition of Done

### Report workflow

Trước khi append Revision 10 vào `report.md`:

1. Đọc toàn bộ report đến Revision 9 và tóm tắt chính xác evidence historical versus final post-change.
2. Ghi source changes thực tế và checksum/index freshness; re-search/re-read các symbol liên quan sau mỗi edit.
3. Tách targeted final, owned disposable, full all-target, clippy, worker/publication và remote CI evidence.
4. Với từng failure/blocked run, ghi command, exit code, target, nguyên nhân và cleanup; không dùng wording “passed” cho run bị interrupt.
5. Chỉ cập nhật aggregate `docs/code-grep/report.md` sau khi phase-4 report ổn định và mọi claim có evidence tương ứng.

### Definition of Done Revision 10

Chỉ ghi **COMPLETED / ACCEPTED** khi tất cả điều kiện sau có evidence sau source changes cuối:

1. Final targeted suites pass với passed/failed/ignored và exit code rõ.
2. Per-path queue/receipt acknowledgement, retry và crash-window tests pass trên MariaDB production path.
3. Worker claim → index transaction → publication → `code_search` visibility pass, gồm delete và stale revision ordering.
4. Journal retention/orphan cleanup giữ recovery obligations và cleanup terminal acknowledged state idempotently.
5. Project/path/checksum/request-key/security isolation pass.
6. Clippy policy command đạt exit 0 hoặc policy-approved result được ghi rõ; không có unresolved Revision 9 defect.
7. Full disposable all-target regression sau final source changes đạt exit 0; ignored tests tách riêng và không được tính là pass.
8. MCP stdio edit lifecycle, discard, conflict, publish fault, restart và queue failure pass trong owned disposable environment.
9. Remote CI evidence có exact SHA/run hoặc được ghi `unavailable`; không thay bằng local claim.
10. Không còn target thực tế nào bị ghi nhầm `PASS` khi chỉ `NOT VERIFIED`, `BLOCKED`, `INTERRUPTED` hoặc historical.

Thiếu final post-change targeted evidence, full all-target exit 0, worker/publication evidence hoặc clippy policy resolution thì Phase 4 vẫn **PARTIAL**.
