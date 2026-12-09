# `code_grep` Phase 4 — Revision 1: Production EditCache / EditWorkspace Integration

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/plan.md`, `docs/code-grep/report.md`, `docs/code-grep/phase-3/report.md`, `docs/edit-section-cache/mota.md`  
> Trạng thái: **PLANNED — Phase 1, 2 và 3 đã COMPLETED / ACCEPTED; Phase 4 chưa triển khai**

---

## 1. Tóm tắt baseline trước Phase 4

### Phase 1–2: domain engine

`code_grep` đã có security boundary, FileService confinement, hard denylist, bounded grep engine, sáu mode, filter/sort/stats/multiline semantics và `EditOverlaySource` abstraction với ba trạng thái:

- `Modified`;
- `Created`;
- `Deleted`.

Disk view và overlay view đã được kiểm tra qua production integration. Overlay bytes không đi vào `CodeCache`.

### Phase 3: MCP integration

MCP bound stdio đã được nghiệm thu với:

- trusted `Session.project_id`;
- schema/validator bounded;
- error mapping;
- audit redaction;
- symbol handoff disk → `code_read`;
- CodeCache non-interference;
- full disposable regression **351 passed / 0 failed / 1 ignored, exit 0**.

Hiện Session vẫn dùng `NoopEditOverlay`; chưa có EditCache/EditWorkspace production lifecycle. Phase 4 chỉ nối implementation workspace thật vào abstraction đã có, không viết lại Phase 1–3.

---

## 2. Mục tiêu Phase 4

1. Implement production `EditCache`/`EditWorkspace` theo key:

```text
(project_id, workspace_id, normalized_relative_path)
```

2. Cung cấp snapshot nhất quán cho `EditOverlaySource`.
3. Gắn workspace vào trusted MCP Session khi edit session bắt đầu.
4. Làm cho `code_grep` và tương lai `code_read` nhìn thấy đúng virtual workspace view:

```text
EditOverlay > CodeCache > FileService
```

5. Giữ staged content hoàn toàn tách khỏi `CodeCache` và committed `code_search` index.
6. Implement lifecycle Modified/Created/Deleted, base checksum và conflict detection.
7. Commit atomic ra disk, invalidate cache đúng thời điểm và dọn overlay an toàn.
8. Bổ sung production integration, concurrency, recovery và full acceptance tests.

---

## 3. Phạm vi và ranh giới

### Trong phạm vi

- EditWorkspace identity và authorization.
- Staged entry storage/lifecycle.
- Snapshot consistency và overlay precedence.
- Begin/stage/read/list/validate/commit/abort/cleanup workflow.
- Base/staged checksum và conflict detection.
- Atomic disk commit qua FileService.
- CodeCache invalidation sau commit thành công.
- MCP Session workspace binding.
- `code_grep` overlay integration và `code_read` overlay read path nếu contract Phase 4 yêu cầu.
- Audit/metrics cho workspace operations.
- Failure recovery, TTL/cleanup và restart semantics theo Edit Session design.

### Ngoài phạm vi

- Không bypass FileService/path policy.
- Không nhận project/root/workspace override không được authorization.
- Không ghi staged content vào CodeCache.
- Không publish staged symbols vào committed `code_search` index trước commit.
- Không làm lại MCP descriptor/registry/schema của Phase 3 trừ field workspace cần thiết.
- Không expose workspace của project này cho project khác.
- Không tự động commit khi chỉ đọc bằng `code_grep`/`code_read`.

---

## 4. Workspace identity và authorization

### 4.1. Key và lifecycle

Mỗi workspace phải có:

- `workspace_id` opaque, không đoán được;
- owner/trusted `project_id`;
- creator/session identity theo policy;
- created/updated timestamps;
- lifecycle state: `Active`, `Committing`, `Committed`, `Aborted`, `Expired`, `Failed`;
- bounded TTL/size/file count.

Mọi lookup, mutation, snapshot và commit phải bind cả `project_id` và `workspace_id`.

### 4.2. Authorization invariants

- Workspace A của project A không thể đọc/mutate từ project B.
- Caller không được đổi `project_id` trong request.
- Session workspace phải được lấy từ trusted server-side binding.
- Workspace ID không thay thế project authorization.
- Deleted/expired/committed workspace không nhận stage mới.

Tests bắt buộc project isolation cho `grep`, `read`, list, commit, abort và cleanup.

---

## 5. Staged entry model

Giữ tương thích với abstraction hiện tại:

```rust
pub enum StagedEntry {
    Modified {
        content: Arc<[u8]>,
        base_sha256: String,
        staged_sha256: String,
    },
    Created {
        content: Arc<[u8]>,
        staged_sha256: String,
    },
    Deleted,
}
```

### Rules

- Relative path phải normalize trước khi lưu.
- Hard denylist áp dụng ngay lúc stage, không chỉ lúc grep/read.
- Không stage absolute path, traversal, control/NUL hoặc symlink-outside-root.
- Modified phải lưu base checksum đã xác nhận từ disk/committed source.
- Created chỉ hợp lệ khi disk path chưa tồn tại theo atomic check.
- Deleted phải giữ đủ base evidence để phát hiện thay đổi trước commit.
- Staged checksum được tính một lần từ exact bytes và không log raw content.
- Mỗi workspace có bounded total bytes/file count/single-file size.
- Duplicate stage cùng path dùng version/sequence rõ ràng; snapshot không trả trạng thái trung gian.

### Transitions

| Current | Operation | Result |
| --- | --- | --- |
| Active | stage modified/created/deleted | Active, version tăng |
| Active | snapshot | immutable snapshot |
| Active | commit | Committing → Committed hoặc Failed |
| Active | abort | Aborted |
| Expired | any mutation | reject |
| Committed/Aborted | any mutation | reject |

---

## 6. Snapshot consistency và overlay source

### 6.1. Atomic snapshot

Implement `EditOverlaySource::snapshot(project_id, workspace_id)` sao cho:

- lock workspace state một lần;
- clone immutable `Arc<[u8]>` entries;
- trả workspace version/generation nếu contract hỗ trợ;
- không giữ lock trong quá trình grep/read;
- không quan sát map nửa cũ/nửa mới;
- entries chỉ của đúng project/workspace;
- Deleted entry được giữ để ẩn disk path.

Snapshot phải có deterministic normalized path ordering hoặc map semantics không phụ thuộc iteration order.

### 6.2. Read precedence

- `code_grep`: `EditOverlay > Disk`.
- `code_read`: `EditOverlay > CodeCache > FileService`.
- Overlay hit không insert staged bytes vào CodeCache.
- `include_overlay=false` phải bỏ qua workspace content theo contract và đọc disk view.
- Workspace mismatch phải fail closed, không fallback sang workspace khác.

### 6.3. Concurrent stage/read

Test concurrent stage/snapshot/grep/read:

- mỗi invocation thấy một snapshot hợp lệ;
- không panic/deadlock;
- không trả content trộn giữa versions;
- version/generation được ghi nhận nếu output/audit contract có field này.

---

## 7. MCP Session binding

- Khi trusted edit session bắt đầu, bind `(project_id, workspace_id)` vào Session.
- Khi session kết thúc/abort/expire, clear binding đúng project.
- `code_grep` lấy workspace từ Session, không tin workspace caller truyền tùy ý.
- Nếu MCP schema cần `workspace_id`, chỉ cho phép server-validated identifier và không cho override bound workspace.
- Session reconnect phải áp dụng policy rõ: reattach authorized workspace hoặc fail closed.
- Tool list/descriptor không tiết lộ workspace khác project.
- Audit ghi workspace identifier đã được redaction policy chấp nhận, không log staged bytes/checksum nhạy cảm.

Bổ sung E2E:

```text
begin edit session
  -> stage Modified/Created/Deleted
  -> MCP code_grep(include_overlay=true)
  -> MCP code_read overlay path/symbol contract
  -> abort hoặc commit
  -> verify view transition
```

---

## 8. Commit và conflict detection

### 8.1. Pre-commit validation

Trước commit:

- workspace state là Active;
- project/root authorization còn hợp lệ;
- mọi path normalize và không denied;
- base checksum của Modified/Deleted vẫn khớp disk;
- Created path vẫn chưa xuất hiện;
- file/bytes/count bounds vẫn hợp lệ;
- no-follow/path policy recheck ngay trước write.

Nếu bất kỳ check nào fail, commit atomic fail và workspace không được coi là committed.

### 8.2. Atomic write

- Dùng FileService/atomic file operation hiện hành.
- Không ghi partial content trực tiếp vào final path.
- Dùng temp file cùng project root/filesystem nếu implementation cần; temp path cũng phải confined và denylist-safe.
- fsync/rename semantics theo platform contract.
- Directory creation/deletion phải bounded và policy-checked.
- Multi-file commit phải có transaction/rollback/recovery strategy rõ ràng.

### 8.3. Conflict outcomes

Phân biệt:

- `base_changed` cho Modified/Deleted;
- `created_path_exists` cho Created;
- `workspace_expired`;
- `workspace_not_found`;
- `commit_in_progress`;
- `filesystem_unavailable`;
- `partial_commit_recovered` nếu recovery contract cần.

Không overwrite external changes mặc định. Không xóa file ngoài staged Deleted set.

---

## 9. CodeCache và code_search index invalidation

Sau commit thành công:

1. Atomic disk commit hoàn tất.
2. Invalidate các `CodeCache` entries bị ảnh hưởng theo `(project_id, path)`.
3. Xóa/đóng workspace overlay sau khi commit state durable.
4. `code_read` đọc disk mới, không stale cache.
5. `code_grep` đọc disk mới ngay lập tức.
6. Enqueue index/worker update theo pipeline hiện hành.
7. Chỉ sau index transaction commit mới coi committed search state đã updated.

Rules:

- Không invalidate CodeCache trước khi disk commit thành công nếu có thể làm mất data đọc hiện hành.
- Không tuyên bố `code_search` đã thấy symbol mới trước worker/index commit.
- Nếu invalidation thất bại, trả telemetry/error recovery rõ và không mất overlay trước khi bảo đảm view nhất quán.
- Workspace cleanup phải idempotent.

Tests commit success, disk write failure, cache invalidation failure, worker enqueue failure và retry/recovery.

---

## 10. Audit, quota và cleanup

Audit bounded cho:

- workspace create/bind/stage/snapshot/commit/abort/expire;
- project/workspace identity theo policy;
- path count/byte count, không raw content;
- operation outcome, conflict category, elapsed time;
- affected file count và index enqueue status.

Không log:

- staged bytes/content;
- raw secret paths/content;
- base/staged checksum nếu policy coi là sensitive;
- absolute root hoặc unauthorized project details.

Implement:

- TTL expiration;
- max workspace bytes/files;
- per-project quota nếu design yêu cầu;
- cleanup retry/idempotency;
- orphan cleanup sau process restart;
- metrics cho active/expired/committed/failed workspaces.

---

## 11. Test plan

### Unit

- key/project/workspace authorization;
- path normalization/denylist at stage;
- Modified/Created/Deleted transitions;
- checksum and conflict classification;
- immutable snapshot/version;
- quota/TTL/bounds;
- commit state machine;
- retry/idempotent cleanup.

### Production integration

- begin/stage/snapshot/grep/read/abort;
- project isolation;
- concurrent snapshot and stage;
- Modified/Created/Deleted overlay;
- include_overlay true/false;
- `code_read` precedence overlay > cache > disk;
- commit atomicity and conflict;
- cache invalidation;
- worker/index enqueue after commit;
- restart/orphan recovery.

### MCP E2E

- authorized workspace binding;
- caller workspace/project override rejection;
- overlay grep/read before commit;
- abort restores disk view;
- commit transitions to disk view;
- stale checksum conflict;
- symbol handoff behavior for staged files;
- audit redaction/quota errors.

Không tạo live relation bằng direct SQL trong test; dùng production edit/parser/index/worker path.

---

## 12. Validation và acceptance

### Targeted

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --lib --no-fail-fast -- --test-threads=1
cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test edit_session --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo clippy --lib --tests
git diff --check
```

Chỉ chạy test target tồn tại; ghi rõ target không tồn tại hoặc bị blocked, không tự tạo PASS.

### Full gate

- Full disposable-schema all-target regression, serial nếu cần.
- Schema/process/fixture cleanup chỉ resource do run tạo.
- Không kế thừa config ngoài ý muốn.
- Báo cáo exact pass/fail/ignored/exit code.
- Local evidence tách khỏi remote CI evidence.
- Kiểm tra restart/recovery trên workspace disposable.

### Definition of Done

Phase 4 chỉ **COMPLETED / ACCEPTED** khi:

1. Workspace identity/project isolation và authorization pass.
2. Modified/Created/Deleted lifecycle pass với immutable snapshot.
3. `code_grep` overlay view đúng trước commit và disk view đúng sau abort/commit.
4. `code_read` precedence overlay > CodeCache > FileService pass; staged bytes không vào CodeCache.
5. Base checksum conflict và Created/Delete race fail closed.
6. Commit atomic/recovery/idempotency pass.
7. CodeCache invalidation chỉ xảy ra sau disk commit thành công.
8. Index/worker publication ordering không claim stale state là current.
9. Quota/TTL/cleanup/restart recovery pass.
10. Audit không leak content/secrets/unauthorized identity.
11. Phase 1–3 regression và full all-target exit `0`; ignored tests tách riêng.
12. Report Phase 4 đọc/tóm tắt report trước khi append evidence mới.

Nếu thiếu commit recovery, cache invalidation, conflict evidence hoặc full acceptance, giữ trạng thái **PARTIAL**.

---

## 13. Report workflow

Trước khi cập nhật `docs/code-grep/phase-4/report.md`:

1. Đọc report hiện tại; nếu chưa tồn tại, ghi rõ và tạo report ban đầu.
2. Tóm tắt status, completed work, validation, failures, ignored, blocked và boundary.
3. So sánh evidence revision mới với summary cũ.
4. Viết section revision mới theo ngày.
5. Append, không xóa lịch sử.
6. Tách unit, production integration, MCP E2E, commit/recovery, cache/index, full-suite và remote CI evidence.
7. Không đánh dấu COMPLETED từ overlay unit tests riêng; phải có production lifecycle và full acceptance.
8. Sau khi report chi tiết ổn định, cập nhật aggregate `docs/code-grep/report.md` bằng summary Phase 4.

---

## 14. Ranh giới bảo mật không đổi

- Không absolute path/project override từ caller.
- Không symlink escape hoặc follow links ngoài root.
- Hard denylist luôn thắng stage/read/grep/commit.
- Không shell/preprocessor/command execution.
- Không zip extraction hoặc unbounded decompression.
- Không raw content trong audit/metrics/errors.
- Không staged data trong CodeCache hoặc committed search index trước commit.
- Mọi file operation qua FileService và authorization boundary.
