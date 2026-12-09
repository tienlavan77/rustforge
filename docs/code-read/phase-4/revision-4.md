# Code Read Phase 4 — Revision 4: Final gate và chuẩn bị Phase 5

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-4/revision-3.md`  
> Trạng thái: **FINAL GATE — TARGETED CACHE INTEGRATION PASS; PHASE 5 CÓ THỂ LẬP KẾ HOẠCH**

## 1. Kết luận từ report

Phase 4 Revision 3 đã xác nhận không có correctness regression và không cần production-code change. Targeted cache integration hiện có:

```text
cached create/modify refresh: PASS
uncached create/modify skip: PASS by policy
exact delete eviction: PASS/idempotent
refresh failure: evict/no stale fallback
Phase 3 TTL/fingerprint metadata: preserved
worker_watcher: 8 passed, 0 failed, 1 ignored
```

Các limitation vẫn còn hiệu lực:

```text
ignored watcher publication test: không phải PASS
rename old/new migration: NOT OPENED
index/graph publication: NOT CLAIMED
MCP/HTTP/daemon: NOT OPENED
full repository: FAIL/PARTIAL
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Phase 4 có thể được xem là ổn định ở targeted scope và có thể bắt đầu lập kế hoạch Phase 5. Điều này không có nghĩa watcher publication test hoặc repository-wide suite đã PASS.

## 2. Acceptance boundary cuối Phase 4

Giữ nguyên các invariant:

```text
FileService là source/fingerprint boundary
(project_id, normalized_relative_path) là cache key
cached-only modify/create refresh
uncached modify/create không preload
exact delete eviction, idempotent
refresh failure không stale fallback
TTL/fingerprint Phase 3 được giữ
hard-cap/accounting/LRU/project isolation được giữ
```

Không nâng các evidence trên thành:

```text
full watcher capability PASS
full rename migration
index/graph publication PASS
MCP capability PASS
cross-process cache sharing
remote CI PASS
production SLO
```

## 3. Hướng dẫn code final gate

### 3.1. Không thay đổi production code nếu không có reproduction

Revision 4 chỉ sửa khi có failure deterministic với:

```text
file:line
event kind + project/path
expected vs actual state
violated invariant
targeted regression test
```

Không thêm full rename migration, MCP registration, HTTP adapter, daemon bridge hoặc index publication vào final gate.

### 3.2. Giữ rename limitation

Notify event hiện không cung cấp old/new identity riêng. Tiếp tục dùng behavior conservative:

```text
remove/refresh an event identity safely
không chuyển entry cũ sang path mới
không suy đoán previous_path
không claim old-to-new migration
```

Full rename chỉ được mở khi có contract rõ về old path, new path, project scope, ordering/generation và failure policy.

### 3.3. Giữ watcher error và lifecycle semantics

Không silent-success các lỗi:

```text
watcher backend failure
FileService refresh failure
missing/excluded source
oversized/capacity rejection
shutdown/cancellation
```

Không spawn detached task chưa có owner và shutdown evidence. Cache watcher integration chỉ được claim trong worker process scope đã kiểm chứng.

## 4. Validation và evidence

Nếu không sửa code, dùng evidence hiện tại để đóng final gate; không chạy lại toàn bộ suite chỉ để tăng số PASS.

Nếu có sửa code, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Báo riêng:

```text
passed
failed
ignored
known unrelated failures
in-process/subprocess scope
remote CI
production SLO
```

Không xóa hoặc enable ignored watcher test chỉ để biến report thành PASS. Failure `mcp_http_isolation` và `skills_api` vẫn là unrelated full-suite failures.

## 5. Cập nhật report sau Revision 4

Nếu không có regression, thêm:

```text
## Phase 4 Revision 4 final gate

Revision 4 found no correctness regression in the targeted SourceWatcher/CodeCache integration and made no production-code change.
Phase 4 cached update/eviction remains PASS at targeted local scope.
Worker watcher evidence remains partial: 8 passed and 1 ignored; the ignored publication test is not counted as PASS.
Rename remains conservative because separate old/new identity is unavailable; full rename migration is NOT OPENED.
Index/graph publication, MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Phase 5 may be planned separately because its MCP registration scope is independent of the known watcher publication limitation.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

Nếu có regression, ghi exact finding, reproduction, fix, files, tests, commands và limitation. Không sửa historical evidence.

## 6. Definition of Done

```text
1. Targeted cached update/eviction behavior không regression.
2. Modify/create/delete failure semantics giữ nguyên.
3. Project/path isolation và FileService boundary giữ nguyên.
4. Phase 3 TTL/fingerprint metadata không bị bỏ qua.
5. Rename limitation được ghi rõ.
6. Ignored watcher publication test vẫn tách khỏi PASS.
7. Không mở MCP/HTTP/daemon/index publication trong final gate.
8. Full repository vẫn FAIL/PARTIAL.
9. Phase 4 artifact đủ ổn định để lập kế hoạch Phase 5.
```

## 7. Handoff

Phase 4 bàn giao:

```text
cached-only modify/create refresh
exact delete eviction
refresh failure/no-stale-fallback policy
TTL/fingerprint integration
project/path isolation
conservative rename limitation
worker watcher targeted evidence
known ignored publication-stage limitation
```

Phase 5 có thể được lập kế hoạch riêng cho MCP registration/catalog/schema/dispatch, nhưng phải giữ watcher/cache và MCP acceptance là hai workstream độc lập.
