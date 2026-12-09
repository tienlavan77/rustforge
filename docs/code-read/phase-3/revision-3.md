# Code Read Phase 3 — Revision 3: Chốt freshness và chuẩn bị Phase 4

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-3/revision-2.md`  
> Trạng thái: **REVIEW GUIDANCE — BASIC FRESHNESS ĐÃ PASS, CHỈ SỬA NẾU CÓ REGRESSION XÁC ĐỊNH**

## 1. Kết luận từ report

Report hiện tại xác nhận Phase 3 Revision 1 và Revision 2 đã đạt targeted freshness gate:

```text
TTL default: 300 seconds (monotonic Instant)
TTL zero: immediate expiration; read path reloads before response
fingerprint: FileService project-scoped size + modified_at
stale/expired read: full bounded FileService reload and atomic replacement
sweeper: bounded synchronous cleanup only; no detached background task claim
```

Evidence:

```text
cache_reloads_after_fingerprint_change: PASS
cache_ttl_zero_forces_reload: PASS
code_read integration: 8 passed, 0 failed, 0 ignored
code_read unit: 10 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS (existing warnings only)
cargo fmt --check: PASS
git diff --check: PASS
```

Review cũng xác nhận không regression trong:

```text
hard-cap accounting
LRU
project isolation
full-file retention
checksum semantics
FileService path policy
```

Vì vậy có thể chốt Phase 3 basic freshness ở targeted scope và chuẩn bị Phase 4. Revision 3 không được biến thành một vòng triển khai mới nếu không có failure cụ thể.

## 2. Ranh giới acceptance phải giữ nguyên

Trạng thái đúng hiện tại:

```text
Phase 3 basic freshness: PASS (targeted local evidence)
FileService-backed fingerprint: IMPLEMENTED
TTL/fingerprint reload: IMPLEMENTED
synchronous bounded sweeper: IMPLEMENTED/TESTABLE
background task ownership/shutdown lifecycle: NOT OPENED
SourceWatcher: NOT OPENED
MCP/HTTP/daemon: NOT OPENED
full repository: FAIL/PARTIAL due known unrelated failures
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Không được nâng thành các claim sau:

```text
production-wide freshness
instantaneous external-edit detection
watcher-driven invalidation
cross-process freshness
repository-wide PASS
remote CI PASS
production SLO
```

Fingerprint `(size, modified_at)` là freshness evidence hiện tại. Timestamp resolution là limitation đã ghi; không mô tả nó như content hash hoặc guarantee phát hiện mọi same-size edit ngay lập tức.

## 3. Hướng dẫn code/review Revision 3

### 3.1. Không sửa behavior đã PASS nếu không có reproduction

Không đổi các semantics sau chỉ vì muốn refactor:

```text
TTL default = 300s
TTL zero = expires immediately
expired/stale = reload trước response
reload = full bounded FileService read
freshness metadata = FileService project-scoped
sweeper = bounded synchronous helper
```

Mọi thay đổi production phải kèm:

```text
minimal reproduction
file:line
expected behavior
actual behavior
why existing evidence không bao phủ
targeted test mới
```

Không thêm speculative singleflight, detached task, persistent cache hoặc fingerprint hash nếu không giải quyết defect đã chứng minh.

### 3.2. Rà soát lỗi correctness còn có thể tồn tại

Nếu tiếp tục review code, chỉ ưu tiên các failure scenario có tác động thực tế:

```text
- stale reload trả bytes cũ khi FileService reload thất bại;
- load cũ overwrite entry mới hơn trong concurrent reload;
- failed replacement làm sai bytes_used/accounting;
- stale/missing/excluded file vẫn được trả như current;
- fingerprint hoặc reload dùng sai project_id/path;
- lock guard bị giữ qua await;
- oversized reload bypass single-file limit/cache capacity;
- expired entry được trả khi sweeper chưa chạy.
```

Không báo cáo style hoặc thiếu metrics như correctness bug nếu không có failure scenario.

### 3.3. Bảo toàn API boundary

Giữ rõ:

```text
legacy read()                     -> uncached compatibility path
server-aware read_with_cache(...) -> AppState-owned Arc<CodeCache>
FileService                       -> source/fingerprint boundary
```

Không tạo cache per request. Không dùng fingerprint để thay thế authorization. Cache key luôn là:

```text
(project_id, normalized_relative_path)
```

Không mở adapter MCP/HTTP hoặc daemon bridge trong Revision 3.

### 3.4. Sweeper và lifecycle

Synchronous sweeper hiện là behavior được chứng minh. Chỉ mở background task ở một revision riêng khi có đầy đủ:

```text
owner lifecycle rõ ràng
cancellation/shutdown handle
bounded cadence
shutdown test
AppState/server integration evidence
```

Không spawn detached Tokio task chỉ để thay đổi wording từ “synchronous helper” sang “background sweeper”. Nếu chưa có lifecycle owner, giữ nguyên `NOT OPENED`.

### 3.5. FileService và security boundary

Mọi source/fingerprint operation phải đi qua FileService. Không thêm raw filesystem access trong cache hoặc test acceptance. Error/log không được chứa:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
absolute project root
sensitive full path
```

Delete/exclusion phải invalidate hoặc evict entry và trả bounded error; không fallback về cached content cũ.

## 4. Tests và validation

### 4.1. Nếu không thay đổi code

Không cần chạy lại toàn bộ test chỉ để lặp evidence đã có. Cập nhật report với kết luận handoff và giữ nguyên các số liệu hiện tại.

### 4.2. Nếu có code change

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thay đổi chạm Phase 1 handoff hoặc AppState, chạy thêm targeted suite tương ứng:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Nếu có test concurrency, dùng barrier/channel hoặc fake FileService seam deterministic; không dựa chỉ vào `sleep` và không claim race proof từ test timing flaky.

### 4.3. Evidence classification

Report phải tách rõ:

```text
unit
integration
in-process targeted
full all-targets
ignored
remote CI
production SLO
```

Full repository vẫn là `FAIL/PARTIAL` do:

```text
mcp_http_isolation
skills_api
```

Các test ignored không được tính là PASS. Không sửa unrelated modules để làm full suite xanh.

## 5. Cập nhật report sau Revision 3

### Nếu không có regression

Thêm section:

```text
## Phase 3 Revision 3 handoff

Revision 3 found no correctness regression in the targeted TTL and FileService-backed fingerprint implementation and made no production-code change.
Phase 3 basic freshness remains PASS at targeted local scope.
The bounded sweeper remains synchronous; background task ownership and shutdown lifecycle are NOT OPENED.
Timestamp-resolution limitations remain documented; SourceWatcher remains the next event-driven phase.
MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

### Nếu phát hiện regression

Ghi exact:

```text
finding: file:line
failure scenario and expected/actual behavior
minimal fix
files changed
new/updated tests
commands and results
remaining limitation
```

Không xóa historical revisions hoặc biến targeted PASS thành repository-wide PASS.

## 6. Definition of Done

Revision 3 hoàn tất khi:

```text
1. Không có correctness regression chưa xử lý trong TTL/fingerprint reload path.
2. Freshness contract vẫn là FileService-backed và project-scoped.
3. TTL/expiry và stale reload không trả cached content cũ.
4. Phase 2 hard-cap/accounting/LRU/isolation vẫn giữ nguyên.
5. FileService vẫn là source và metadata boundary.
6. Synchronous sweeper không bị mô tả thành lifecycle-owned background task.
7. Không thêm SourceWatcher, MCP, HTTP hoặc daemon behavior.
8. Targeted/full/ignored/remote evidence được phân biệt.
9. Full repository vẫn ghi FAIL/PARTIAL và không claim production SLO.
10. Artifact Phase 3 đủ ổn định để mở kế hoạch Phase 4.
```

## 7. Handoff sang Phase 4

Phase 3 bàn giao các artifact:

```text
TTL 300s và TTL-zero semantics
monotonic expiration
FileService fingerprint contract
stale/expired full reload
atomic replacement/accounting behavior
bounded synchronous sweeper
known timestamp-resolution limitation
```

Phase 4 Revision 1 mới được phép thiết kế:

```text
SourceWatcher modify/create -> update-if-cached
SourceWatcher delete       -> eviction
SourceWatcher rename       -> old/new identity policy
watcher event ordering and generation propagation
```

Phase 4 không được dùng watcher implementation để che giấu gap của Phase 3; mọi freshness contract đã chốt phải được tái sử dụng và kiểm chứng qua production path.
