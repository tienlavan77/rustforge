# `code_grep` Phase 4 — Revision 2: MCP Edit Session, Commit Pipeline và Read Overlay

> Ngày: 2026-12-10
> Tài liệu đầu vào: `docs/code-grep/phase-4/report.md`, `revision-1.md`, `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`
> Trạng thái trước revision: **PARTIAL — EditWorkspace foundation đã triển khai; MCP edit lifecycle, commit pipeline và `code_read` overlay còn thiếu**

---

## 1. Tóm tắt report hiện tại

### Đã hoàn thành trong Revision 1 — không triển khai lại

Revision 1 đã tạo nền `EditWorkspace` production trong `src/modules/tools/edit_overlay.rs` và nối sơ bộ vào MCP session:

- Workspace bounded, project-scoped, có opaque workspace identity và lifecycle metadata.
- Project authorization, path normalization, hard denylist, quota file/byte và SHA-256 evidence cơ bản.
- `write_file`/`delete_file` staging qua `FileService`; staged bytes vẫn ở memory, chưa ghi disk.
- Immutable overlay snapshot; `Modified`/`Created`/`Deleted` được `code_grep` áp dụng đúng.
- MCP `Session` đã có `EditWorkspace` implementation và `active_workspace_id` plumbing.
- `code_grep` nhận workspace binding từ server-side session thay vì caller workspace.
- Unit và `code_grep` integration targeted đã pass:
  - `edit_overlay`: **3 passed / 0 failed / 0 ignored**.
  - `code_grep`: **11 passed / 0 failed / 0 ignored**.
  - `cargo check --all-targets`: **PASS**.
  - `cargo fmt --all`: **PASS**.

### Gaps cần xử lý trong Revision 2

Theo report hiện tại, các phần sau chưa triển khai:

1. MCP schemas/handlers cho toàn bộ edit lifecycle và mutation tools.
2. Bind/clear workspace thật sự trong `Session`; field `active_workspace_id` hiện mới là plumbing.
3. Atomic multi-file commit, rollback/recovery và conflict revalidation.
4. Invalidate `CodeCache` sau disk commit thành công.
5. Enqueue worker và bảo đảm thứ tự publication vào committed `code_search` index.
6. `code_read` chưa đọc `EditOverlay`; hiện vẫn là `CodeCache`/`FileService`.
7. TTL/expiry, restart/orphan cleanup, audit/metrics và concurrency tests.
8. Full MCP E2E và full disposable all-target acceptance.

Revision 2 phải triển khai và kiểm chứng các gap trên; không đánh dấu Phase 4 hoàn tất chỉ dựa trên unit fixture hoặc `code_grep` overlay test.

---

## 2. Mục tiêu Revision 2

1. Expose bộ MCP edit tools trên bound stdio với trusted `Session.project_id` và server-owned active workspace:
   - `edit_begin`;
   - `edit_status`;
   - `edit_diff`;
   - `edit_file`;
   - `write_file`;
   - `delete_file`;
   - `apply_patch`;
   - `edit_commit`;
   - `edit_discard`.
2. Hoàn thiện lifecycle binding:
   - `edit_begin` tạo và bind một workspace vào session;
   - mutation/read/status/diff/commit/discard chỉ dùng workspace đã bind;
   - commit/discard/expire/reconnect xử lý binding rõ ràng và fail closed.
3. Nối `code_read` vào precedence:

```text
EditOverlay > CodeCache > FileService
```

4. Implement commit pipeline an toàn:
   - preflight mọi file trước khi ghi;
   - conflict detection cho Modified/Deleted/Created;
   - atomic write qua `FileService`;
   - rollback/recovery bounded cho multi-file commit;
   - chỉ invalidate `CodeCache` sau disk commit thành công;
   - enqueue worker sau commit durable.
5. Giữ `code_search` chỉ nhìn committed index; không publish staged symbols trước worker/index transaction commit.
6. Bổ sung production-path tests cho vòng:

```text
code_search -> code_read -> edit_begin -> edit mutation
  -> code_grep/code_read overlay -> edit_diff
  -> edit_discard hoặc edit_commit
  -> cache invalidation -> worker -> code_search
```

---

## 3. Invariants bắt buộc

- `project_id` chỉ lấy từ trusted `Session`; không nhận `project_id`, `root` hoặc workspace authorization từ arguments.
- Caller không được override `workspace_id`; nếu request có property không nằm trong schema thì reject trước side effect.
- Workspace key và mọi lookup phải bind cả `(project_id, workspace_id)`.
- Mọi filesystem read/write/metadata/checksum/atomic operation đi qua `FileService` và `path_policy`.
- Hard denylist thắng mọi edit operation, overlay read, grep, commit và cleanup.
- Mutation trước commit chỉ thay đổi overlay; disk, `CodeCache` và committed `code_search` index không đổi.
- `code_grep` tiếp tục **không chạm `CodeCache`**.
- Staged bytes tuyệt đối không được insert/update/evict trong `CodeCache`.
- `code_search` không thấy Modified/Created/Deleted staged state trước worker publication.
- Không overwrite external change khi base checksum không còn khớp.
- Không log raw content, patch, matched text, secret path, staged bytes hoặc sensitive checksum.
- Mọi output, diff, audit, quota và retry đều bounded.
- Không giữ lock workspace qua `.await`; snapshot phải immutable và nhất quán.

---

## 4. MCP edit tool contract

### 4.1. Registry và exposure

Cập nhật nhất quán các lớp đã có của MCP:

- `ToolCapability` và `ToolHandler` cho từng edit tool hoặc một capability group rõ ràng.
- Builtin descriptor/schema.
- Persistence projection/catalog/handler allowlist.
- Bound stdio dispatch.
- HTTP/unbound filtering: không expose edit tools nếu thiếu trusted project/session context.
- Stable domain-to-MCP errors, không trả stack trace/absolute root/raw content.

Không được chỉ thêm descriptor mà thiếu handler, persistence mapping hoặc allowlist.

### 4.2. Lifecycle

#### `edit_begin`

- Không nhận `project_id`, `root` hoặc caller-owned `workspace_id`.
- Tạo opaque workspace id bằng server.
- Nếu session đã có active workspace, trả `workspace_already_active` và không tạo workspace thứ hai âm thầm.
- Trả metadata bounded: workspace state, version/generation, TTL/expiry, quota counters.
- Bind workspace atomically vào session sau khi workspace creation thành công.

#### `edit_status`

- Chỉ đọc active workspace của trusted session.
- Trả state, version, file count theo Modified/Created/Deleted, total bytes, bounded path list và truncation indicator.
- Không trả staged content hoặc secret metadata.

#### `edit_diff`

- Sinh unified diff bounded giữa base disk và staged snapshot.
- Có thể lọc một normalized relative path; path phải qua cùng authorization/denylist.
- Không để diff vượt output limit; phải trả `truncated` rõ ràng.
- Không ghi diff raw vào audit.

#### `edit_discard`

- Chuyển workspace sang `Aborted` hoặc lifecycle state tương đương.
- Không ghi disk, không invalidate `CodeCache`, không enqueue worker.
- Clear active binding chỉ sau khi state transition thành công.
- Idempotency/retry phải có contract rõ; workspace khác hoặc project khác fail closed.

#### `edit_commit`

- Chỉ commit active workspace và chỉ một commit được chạy tại một thời điểm.
- Chuyển `Active -> Committing` trước preflight/write.
- Thành công: `Committed`, clear binding, trả affected paths/counts và worker enqueue status.
- Conflict hoặc write failure: không báo committed; giữ recovery state/overlay theo contract để retry hoặc abort an toàn.

### 4.3. Mutation

#### `edit_file`

Input bounded tối thiểu:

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

- Nếu path chưa staged, đọc base qua `FileService`, lưu base checksum rồi apply trên disk content.
- Nếu path đã staged, apply trên staged content nhưng giữ nguyên `base_sha256` gốc.
- `replace_all=false` yêu cầu đúng một occurrence; zero hoặc nhiều occurrence là lỗi bounded.
- `expected_sha256`, nếu có, phải so với content version mà operation thực sự sửa.
- Không ghi disk hoặc CodeCache.

#### `write_file`

- Path chưa tồn tại: `Created`.
- Path tồn tại: `Modified`, giữ base checksum gốc.
- Repeated write cùng path không làm mất base evidence.
- Bounded bytes, UTF-8/binary policy và denylist được kiểm tra trước khi thay staged state.

#### `delete_file`

- File disk tồn tại: `Deleted` và giữ `base_sha256`.
- File vừa `Created` trong workspace: remove overlay entry, không tạo Deleted marker.
- Commit phải fail nếu base checksum của file Deleted đã thay đổi.

#### `apply_patch`

- Parse patch bounded, không shell/preprocessor và không chạy command.
- Hỗ trợ Modify/Create/Delete theo contract.
- Normalize và authorize toàn bộ paths trước khi apply.
- Apply trên temporary workspace state; nếu bất kỳ hunk/path/quota check nào fail thì rollback toàn bộ operation, không để trạng thái nửa patch.
- Không cho patch truy cập absolute path, traversal, symlink escape hoặc denylist.

---

## 5. `code_read` overlay integration

Hiện `read_with_cache` trong `src/modules/tools/code_read.rs` đi thẳng vào `CodeCache` rồi `FileService`. Cần thêm một entrypoint có overlay context, không phá contract caller hiện tại:

```rust
read_with_overlay(
    files: &FileService,
    cache: &CodeCache,
    overlay: &dyn EditOverlaySource,
    project_id: u64,
    workspace_id: Option<&str>,
    request: ReadCodeRequest,
) -> Result<ReadCodeResponse, CodeReadError>
```

### Required behavior

1. Normalize/check denylist/exclude trước mọi cache hoặc overlay lookup.
2. Nếu `include_overlay=true` và workspace có entry:
   - `Deleted` -> `file_not_found`/`deleted_in_workspace` ổn định;
   - `Modified`/`Created` -> đọc line range từ exact staged bytes;
   - trả source/dirty/workspace metadata theo response contract;
   - không gọi `CodeCache::insert`, không update LRU và không làm tăng cache entry bytes.
3. Nếu không có overlay hoặc `include_overlay=false`, dùng `read_with_cache` hiện tại.
4. Overlay checksum là staged checksum; expected checksum mismatch phải fail closed hoặc trả stale theo contract thống nhất.
5. Không để `read_indexed_symbol_with_cache` lấy line span cũ của committed index rồi cắt file Modified/Created.
   - Cách ưa tiên: resolve symbol span từ parser/overlay-aware symbol path nếu Phase 4 đã có contract.
   - Nếu chưa có overlay symbol index, trả lỗi rõ `staged_file_unindexed`/`symbol_not_available_in_overlay`, không trả nội dung sai.
6. `code_read` của file không staged vẫn giữ behavior `CodeCache > FileService` và checksum/fingerprint validation hiện tại.

### Tests bắt buộc

- Modified/Created/Deleted overlay qua production read entrypoint.
- `include_overlay=true/false`.
- expected staged checksum đúng/sai.
- staged bytes không xuất hiện trong CodeCache.
- committed symbol read trước/sau edit không trả line range sai.
- project/workspace mismatch fail closed.

---

## 6. Commit pipeline và recovery

### 6.1. Preflight — không được ghi nếu chưa pass toàn bộ

Snapshot immutable workspace rồi kiểm tra tất cả entries:

- state là `Active`;
- project/root authorization còn hợp lệ;
- paths normalize và không denied;
- Modified: current disk checksum == `base_sha256`;
- Deleted: current disk checksum == `base_sha256`;
- Created: path vẫn chưa tồn tại;
- quota/count/bytes vẫn hợp lệ;
- no-follow/path policy recheck ngay trước write;
- không có duplicate/conflicting operation.

Một failure phải trả category ổn định (`base_changed`, `created_path_exists`, `workspace_expired`, `filesystem_unavailable`, …) và chưa được coi là committed.

### 6.2. Atomic multi-file strategy

Dùng abstraction atomic hiện có của `FileService`; nếu chưa có thì bổ sung boundary production, không gọi `std::fs` trực tiếp từ MCP handler.

- Tạo temporary files trong project root, tên opaque, confined và denylist-safe.
- Fsync/rename/delete semantics phải được document theo platform contract.
- Ghi transaction manifest/recovery metadata bounded nếu cần restart recovery.
- Nếu lỗi giữa chừng, rollback các path đã thay đổi hoặc chuyển workspace sang recovery state rõ ràng.
- Recovery phải idempotent; retry không nhân đôi write, không xóa file ngoài staged set.
- Không xóa overlay trước khi disk commit durable và recovery metadata an toàn.

### 6.3. Post-commit ordering

Thứ tự bắt buộc:

```text
preflight snapshot
  -> atomic disk commit durable
  -> invalidate CodeCache(project_id, affected_paths)
  -> mark workspace Committed / clear overlay binding
  -> enqueue worker/index update
  -> return committed response
```

Nếu cache invalidation hoặc enqueue thất bại:

- không báo toàn bộ pipeline là thành công nếu view/index chưa nhất quán;
- giữ telemetry/recovery state rõ;
- cleanup phải retry/idempotent;
- không để `code_read` trả CodeCache cũ sau disk commit.

`code_search` chỉ được coi là thấy revision mới sau worker/index transaction commit, không chỉ sau enqueue.

---

## 7. TTL, restart và concurrency

Implement hoặc hoàn thiện:

- TTL expiration cho workspace Active và Committing theo policy.
- Expired workspace không nhận mutation/commit; snapshot fail closed hoặc trả empty theo contract đã chọn.
- Orphan cleanup sau process restart; không tự động commit overlay.
- Cleanup retry/idempotency và bounded memory release.
- Concurrent mutation/snapshot: mỗi grep/read thấy một immutable generation, không map nửa cũ/nửa mới.
- Concurrent commit/discard/mutation: chỉ một state transition thắng; không deadlock, không giữ lock qua await.
- Session reconnect: chỉ reattach workspace nếu authorization + TTL + ownership còn hợp lệ; nếu không, fail closed và cleanup theo policy.

---

## 8. Test plan Revision 2

### Unit

- Session bind/clear và active-workspace exclusivity.
- All MCP argument bounds/unknown property/nullable/mutual exclusion.
- `edit_file` occurrence semantics và repeated staged edit giữ base checksum.
- `write_file` Created/Modified transition.
- `delete_file` Deleted transition và Created-then-delete cancellation.
- `apply_patch` all-or-nothing behavior.
- Preflight conflict categories.
- Cache invalidation ordering và idempotent cleanup.
- TTL/expiry/quota/restart state transitions.

### Production integration

- `edit_begin -> write/edit/delete -> snapshot` qua production `EditWorkspace`.
- `code_grep` overlay trước commit và disk view khi `include_overlay=false`.
- `code_read` overlay precedence, CodeCache non-interference và stale checksum behavior.
- Project A/B isolation cho workspace, grep, read, status, diff, commit và discard.
- Atomic multi-file commit success.
- Modified/Deleted base conflict và Created path race.
- Disk failure/rollback/recovery.
- Cache invalidation sau commit; worker enqueue sau disk durable.
- `code_search` không thấy staged state trước worker và thấy state mới sau worker commit.

### MCP E2E

```text
bound session
  -> edit_begin
  -> code_search committed symbol
  -> code_read committed source
  -> edit_file / write_file / delete_file / apply_patch
  -> edit_status / edit_diff
  -> code_grep(include_overlay=true)
  -> code_read(include_overlay=true)
  -> assert code_search remains committed-only
  -> edit_discard
  -> assert disk/cache/index unchanged

repeat edit_begin + mutation
  -> edit_commit
  -> assert disk and code_grep/code_read new view
  -> assert CodeCache invalidated
  -> wait worker production path
  -> assert code_search new checksum/symbol
```

Không tạo live relation/index row bằng direct SQL trong acceptance test; dùng production parser/worker/index path.

---

## 9. Validation gate

Chạy các target thực sự tồn tại, ghi rõ target không tồn tại hoặc bị blocked:

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --lib edit_overlay --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test edit_session --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo clippy --lib --tests
git diff --check
```

Nếu test target chưa tồn tại, không tự tạo PASS; ghi `not present` trong report.

Sau targeted tests:

- chạy full disposable-schema all-target regression;
- serial test threads nếu harness cần;
- tách local evidence, ignored tests, blocked/environment failures và remote CI evidence;
- ghi exact pass/fail/ignored/exit code và cleanup schema/process/fixture.

---

## 10. Definition of Done cho Revision 2

Revision 2 chỉ được ghi **COMPLETED / ACCEPTED** nếu có evidence production cho tất cả mục sau:

1. MCP registry/schema/handler/allowlist cho toàn bộ edit tools nhất quán.
2. `edit_begin` bind workspace server-side; commit/discard/expire/reconnect clear hoặc reattach đúng policy.
3. `edit_file`, `write_file`, `delete_file`, `apply_patch` chỉ mutate overlay và có quota/security/atomic operation semantics.
4. `code_grep` vẫn thấy overlay đúng và không chạm `CodeCache`.
5. `code_read` đọc `EditOverlay > CodeCache > FileService`; staged bytes không vào CodeCache.
6. `code_read` không trả line span/symbol body sai cho file staged.
7. Preflight conflict cho Modified/Deleted/Created pass.
8. Multi-file commit atomic/recovery/idempotency pass qua FileService.
9. CodeCache invalidation chỉ sau disk commit durable.
10. Worker/index enqueue và publication ordering pass; `code_search` committed-only trước worker.
11. TTL/quota/restart/orphan cleanup/concurrency pass.
12. Audit/error/output không leak raw content, patch, secret hoặc unauthorized identity.
13. Phase 1–3 regression và full disposable all-target regression exit `0`; ignored tests tách riêng.
14. `phase-4/report.md` được đọc và tóm tắt trước khi append evidence Revision 2.

Nếu thiếu MCP E2E, commit recovery, `code_read` overlay evidence, cache invalidation hoặc full acceptance, giữ trạng thái **PARTIAL**.

---

## 11. Quy trình cập nhật report

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc toàn bộ report hiện tại, gồm baseline và Revision 1.
2. Tóm tắt status, implemented scope, validation, failures, ignored, blocked và out-of-scope boundary.
3. Chỉ ghi thay đổi/evidence mới của Revision 2; không lặp lại foundation Revision 1 như implementation mới.
4. Tách riêng MCP registry/dispatch, workspace lifecycle, mutation, `code_read`, commit/recovery, cache invalidation, worker/index, concurrency, full suite và ignored tests.
5. Không gọi targeted PASS là full acceptance.
6. Nếu aggregate exit khác `0`, ghi chính xác `FAILED` hoặc `BLOCKED`; không claim `COMPLETED`.
7. Sau khi report chi tiết ổn định mới cập nhật aggregate `docs/code-grep/report.md` bằng summary Phase 4.
