# Code Read Phase 3 — Revision 4: Final freshness gate và handoff

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-3/revision-3.md`  
> Trạng thái: **FINAL REVIEW GUIDANCE — READY FOR PHASE 4 HANDOFF**

## 1. Kết luận từ report

Phase 3 Revision 3 đã xác nhận không có correctness regression trong implementation freshness hiện tại và không cần production-code change. Contract được chấp nhận:

```text
TTL default = 300s monotonic
TTL zero = immediate expiration and reload before response
fingerprint = FileService project-scoped size + modified_at
stale/expired = full bounded reload with atomic cache replacement
sweeper = bounded synchronous cleanup only
```

Evidence hiện tại:

```text
code_read unit: 10 passed, 0 failed, 0 ignored
code_read integration: 8 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS (existing warnings only)
cargo fmt --check: PASS
git diff --check: PASS
full repository: FAIL/PARTIAL (mcp_http_isolation, skills_api)
ignored: graph_reconciliation x2, worker_watcher x1
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Timestamp resolution vẫn là limitation đã ghi của fingerprint `(size, modified_at)`. Phase 3 đã đủ ổn định để bàn giao Phase 4, với điều kiện không nâng targeted evidence thành production-wide guarantee.

## 2. Trạng thái acceptance phải giữ nguyên

```text
Phase 3 basic freshness: PASS (targeted local evidence)
FileService-backed fingerprint: IMPLEMENTED
TTL/fingerprint reload: IMPLEMENTED
bounded synchronous sweeper: IMPLEMENTED/TESTABLE
background task ownership/shutdown lifecycle: NOT OPENED
SourceWatcher: NOT OPENED
MCP/HTTP/daemon: NOT OPENED
full repository: FAIL/PARTIAL
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Không được claim:

```text
instantaneous external-edit detection
all same-size edits detected immediately
watcher-driven invalidation
cross-process freshness
repository-wide PASS
remote CI PASS
production SLO
```

## 3. Hướng dẫn code Revision 4

### 3.1. Không mở thêm implementation nếu không có defect

Revision 4 là final gate, không phải thêm một vòng refactor. Chỉ sửa production code khi có:

```text
file:line
minimal deterministic reproduction
expected vs actual behavior
violated Phase 2/3 invariant
targeted regression test
```

Không thêm speculative:

```text
singleflight
detached Tokio task
persistent cache
content-hash fingerprint
MCP/HTTP adapter
SourceWatcher behavior
```

Các thay đổi trên chỉ hợp lệ khi thuộc một revision/phase riêng với acceptance contract riêng.

### 3.2. Kiểm tra các invariant correctness cuối cùng

Nếu thực hiện final review, ưu tiên đúng các scenario sau:

```text
- expired entry được trả khi sweeper chưa chạy;
- stale reload lỗi nhưng cache vẫn trả bytes cũ như current;
- reload cũ overwrite entry mới hơn;
- failed replacement làm sai bytes_used;
- missing/excluded source không evict/invalidate;
- fingerprint/reload dùng sai project_id hoặc normalized path;
- lock guard đi qua await;
- oversized reload bypass hard cap/single-file limit;
- cache hit bypass FileService fingerprint boundary.
```

Nếu không tái hiện được scenario qua production path hoặc deterministic test seam, không ghi finding correctness.

### 3.3. Bảo toàn boundaries

Mọi source và metadata read phải đi qua FileService. Cache key giữ nguyên:

```text
(project_id, normalized_relative_path)
```

Giữ API boundary:

```text
legacy read()                     -> uncached compatibility path
server-aware read_with_cache(...) -> AppState-owned Arc<CodeCache>
```

Không dùng fingerprint như authorization. Không tạo cache per request. Không để file deletion/exclusion fallback về cached source cũ.

### 3.4. Sweeper lifecycle không thuộc final gate

Synchronous bounded sweeper hiện đã có evidence. Background task chỉ được mở khi có:

```text
server/AppState lifecycle owner
cancellation/shutdown handle
testable bounded cadence
shutdown integration test
```

Cho đến lúc đó, phải giữ wording:

```text
background sweeper ownership: NOT OPENED
```

Không spawn detached task để thay đổi status mà chưa có shutdown evidence.

## 4. Validation và evidence

### Nếu không có code change

Không cần lặp lại toàn bộ tests. Có thể dùng evidence hiện tại để ghi handoff, miễn là không sửa số liệu lịch sử.

### Nếu có code change

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm AppState hoặc Phase 1 handoff, chạy thêm:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Nếu chạy full suite, báo riêng:

```text
passed
failed
ignored
known unrelated failures
```

Không sửa `mcp_http_isolation` hoặc `skills_api` chỉ để đổi classification. Ignored tests không được tính là PASS.

## 5. Cập nhật report sau Revision 4

Nếu final review không tìm thấy regression, thêm section:

```text
## Phase 3 Revision 4 final gate

Revision 4 found no correctness regression in the targeted TTL and FileService-backed fingerprint implementation and made no production-code change.
Phase 3 basic freshness remains PASS at targeted local scope and is ready for Phase 4 handoff.
The synchronous bounded sweeper remains cleanup-only; background task ownership and shutdown lifecycle are NOT OPENED.
Timestamp-resolution limitations remain documented.
SourceWatcher is the next separately scoped phase; MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

Nếu có regression và đã sửa, report phải ghi:

```text
finding: file:line
reproduction and expected/actual result
minimal fix
files changed
new/updated tests
commands and exact results
remaining limitations
```

Không xóa historical evidence và không đổi targeted PASS thành repository-wide PASS.

## 6. Definition of Done

Final gate đạt khi:

```text
1. Không còn correctness regression đã tái hiện trong TTL/fingerprint reload path.
2. Freshness metadata và source đều qua FileService, project-scoped.
3. TTL/expiry và stale reload không trả cached content cũ.
4. Atomic replacement giữ hard-cap, accounting, LRU và project isolation.
5. Synchronous sweeper bounded và không bị mô tả là lifecycle-owned background task.
6. Phase 1 path, exclusion, UTF-8, checksum và response bounds không bị bypass.
7. Không mở SourceWatcher/MCP/HTTP/daemon trong Phase 3 final gate.
8. Evidence targeted/full/ignored/remote được phân biệt.
9. Full repository vẫn giữ FAIL/PARTIAL.
10. Phase 3 artifact sẵn sàng cho kế hoạch Phase 4.
```

## 7. Handoff sang Phase 4

Bàn giao các artifact đã chốt:

```text
TTL 300s và TTL-zero semantics
monotonic expiration
FileService fingerprint contract
full bounded stale/expired reload
atomic replacement và accounting behavior
bounded synchronous sweeper
known timestamp-resolution limitation
```

Phase 4 Revision 1 sẽ thiết kế riêng:

```text
SourceWatcher modify/create -> update-if-cached
SourceWatcher delete       -> eviction
SourceWatcher rename       -> old/new identity policy
event ordering và generation propagation
watcher lifecycle và failure handling
```

Phase 4 phải tái sử dụng freshness contract đã chốt, không dùng watcher để che giấu hoặc thay đổi semantics TTL/fingerprint của Phase 3.
