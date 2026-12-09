# Code Read Phase 3 — Revision 2: Review freshness implementation

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-3/revision-1.md`  
> Trạng thái: **IMPLEMENTATION REVIEW — BASIC FRESHNESS ĐÃ PASS Ở TARGETED SCOPE**

## 1. Kết luận từ report

Phase 3 Revision 1 đã triển khai freshness process-local:

```text
FileFingerprint = project-scoped size + modified_at from FileService
CodeCacheEntry   = monotonic inserted_at/expires_at + source_fingerprint
TTL default      = 300 seconds
TTL zero         = expires immediately; read path reloads before response
sweeper          = bounded synchronous eviction helper (caller controls cadence)
stale hit       = fingerprint mismatch or expiry -> full FileService reload
```

Report ghi nhận:

```text
cache_reloads_after_fingerprint_change: PASS
cache_ttl_zero_forces_reload: PASS
code_read integration: 8 passed, 0 failed, 0 ignored
code_read unit: 10 passed, 0 failed, 0 ignored
git diff --check: PASS
```

Kết luận hiện tại:

```text
Phase 3 basic freshness: PASS theo targeted local evidence
freshness boundary: FileService-backed
TTL/fingerprint reload: IMPLEMENTED
sweeper cadence/shutdown ownership: bounded synchronous API, chưa có server task lifecycle
SourceWatcher: NOT OPENED
MCP/HTTP/daemon: NOT OPENED
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Có thể tiếp tục review và chốt Phase 3 basic freshness. Không được gọi đây là production-wide freshness hoặc event-driven invalidation.

## 2. Hướng dẫn review/code tiếp theo

### 2.1. Giữ `FileService` là metadata boundary duy nhất

Mọi fingerprint hiện tại phải đi qua `FileService::file_fingerprint` hoặc API project-scoped tương đương. Không thêm:

```text
std::fs::metadata
std::fs::read
 tokio::fs trực tiếp trong code_read/cache
absolute project-root access
```

Fingerprint phải luôn gắn với:

```text
project_id + normalized_relative_path
```

Không dùng `size + modified_at` như authorization. Đó chỉ là freshness evidence. Không cho caller thay thế trusted project scope.

### 2.2. Giữ semantics TTL hiện tại

Không đổi behavior đã có evidence nếu không có reproduction cụ thể:

```text
TTL default = 300 seconds
TTL = 0     -> entry expires immediately
expired     -> reload full bounded file before response
```

Entry hết hạn không được trả content cũ trong lúc sweeper chưa chạy. Sweeper chỉ là cleanup; correctness phải nằm trong read path.

Dùng monotonic time cho TTL. Không dùng wall-clock để so deadline. Nếu sửa clock hoặc config, phải cập nhật test cho:

- trước expiry;
- đúng boundary expiry;
- sau expiry;
- TTL zero;
- reload thành công và reload lỗi.

### 2.3. Rà soát stale reload và atomic replacement

Stale/expired hit phải giữ flow:

```text
lookup entry
  -> fingerprint/TTL check
  -> unlock cache
  -> FileService full bounded read
  -> validate UTF-8/checksum/line metadata
  -> atomic replace
  -> slice response
```

Không giữ cache lock qua async FileService operation. Không trả cached bytes cũ khi reload thất bại. Không insert partial entry.

Nếu implementation có generation/token để bảo vệ reload, phải kiểm tra:

```text
load cũ không overwrite entry mới hơn
replace không làm sai bytes_used
project A không dùng generation của project B
snapshot Arc vẫn đọc được sau eviction
```

Nếu chưa có test stale reload đồng thời, bổ sung test ở mức deterministic seam thay vì sleep timing:

```text
request A bắt đầu reload version A và bị giữ lại
request B commit version B
request A hoàn tất
assert cache/response không quay lại version A
```

Chỉ thêm cơ chế singleflight/generation nếu review chứng minh race correctness thật; không thêm speculative complexity.

### 2.4. Kiểm tra fingerprint edge cases

Bổ sung hoặc rà soát test cho:

```text
same size + modified_at changed -> reload
size changed -> reload
unchanged fingerprint -> cache hit
file missing -> evict/invalidate và trả bounded error
file excluded -> không trả stale source
modified_at unavailable/unsupported -> error policy rõ ràng
```

Không dùng cached checksum để làm current fingerprint. Cached checksum chỉ là checksum của bytes đã đọc; fingerprint hiện tại phải lấy từ FileService theo contract.

Nếu filesystem timestamp có độ phân giải thấp, không claim rằng mọi external edit được phát hiện chỉ bằng `(size, modified_at)`. Ghi limitation này hoặc mở rộng fingerprint contract bằng FileService trước khi claim mạnh hơn.

### 2.5. Giữ hard-cap và Phase 2 invariants

Freshness reload là replace, không phải đường vòng quanh cache. Mọi reload phải tiếp tục giữ:

```text
MAX_CACHE_BYTES = 524_288_000
bytes_used <= hard cap
content + line metadata + key bytes + entry metadata accounting
LRU ordering
project/path isolation
full-file retention
oversized rejection
no-bypass on capacity failure
```

Test đặc biệt:

- reload file lớn hơn single-file limit;
- reload làm entry mới lớn hơn entry cũ;
- reload bị reject bởi capacity;
- reload lỗi sau khi fingerprint stale;
- accounting sau failed reload không đổi sai;
- old snapshot vẫn đọc được sau successful replacement/eviction.

### 2.6. Sweepeer hiện tại là synchronous bounded helper

Report nói sweeper hiện là bounded synchronous API và caller kiểm soát cadence. Giữ claim chính xác:

```text
sweeper helper: IMPLEMENTED/TESTABLE
background task owned by AppState/server lifecycle: NOT OPENED
shutdown-aware task: NOT CLAIMED
```

Không tự spawn detached Tokio task trong Revision 2 để làm report trông đầy đủ. Background lifecycle chỉ nên mở khi có owner rõ ràng, cancellation handle, shutdown test và server integration; có thể thuộc một revision/phase riêng.

Synchronous sweeper phải:

- có batch bound;
- evict đúng expired entries;
- cập nhật accounting/LRU state an toàn;
- không chứa raw source trong log/error;
- không làm read path phụ thuộc vào timing của sweeper.

### 2.7. Không mở Phase 4 trong revision này

Không triển khai hoặc claim:

```text
SourceWatcher modify/create update-if-cached
SourceWatcher delete/rename eviction
watcher event ordering
watcher-to-cache generation propagation
MCP registration
HTTP route
cross-process daemon/bridge freshness
```

Fingerprint check trên read path không phải SourceWatcher. TTL sweeper cũng không thay thế event-driven watcher.

## 3. Tests và validation

Chỉ thêm test nếu test chứng minh invariant chưa có evidence. Không lặp lại toàn bộ suite chỉ để tăng số PASS.

### 3.1. Targeted freshness tests

Nếu code được chỉnh, ưu tiên:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm AppState hoặc Phase 1 handoff, chạy thêm targeted tests tương ứng. Nếu chạm search handoff:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

### 3.2. Evidence phải phân biệt

Report phải tách:

```text
unit tests
integration tests
in-process targeted evidence
full all-targets result
ignored tests
remote CI
production SLO
```

Full suite vẫn không được gọi PASS nếu còn:

```text
mcp_http_isolation
skills_api
```

Ignored `graph_reconciliation` và `worker_watcher` không được tính là capability PASS.

## 4. Security và error behavior

Freshness errors phải giữ bounded domain/AppError semantics của Phase 1. Không trả:

```text
raw source
absolute project root
secret/token/password
DATABASE_URL
Authorization header
sensitive full path
```

Khi file đã bị delete hoặc exclude:

```text
cache entry không được dùng như current source
entry được evict/invalidate theo policy
trả error bounded qua FileService/domain mapping
```

Không biến `stale_against_expected` thành bằng chứng rằng cache freshness đã được kiểm tra; response checksum và current fingerprint là hai contract khác nhau.

## 5. Cập nhật report sau Revision 2

### Nếu review không tìm thấy gap

Thêm section:

```text
## Phase 3 Revision 2 review

Revision 2 reviewed the Phase 3 TTL and FileService-backed fingerprint implementation.
The targeted freshness gate remains PASS: fingerprint changes trigger full reloads and TTL zero does not return expired content.
The read path remains the correctness boundary; the bounded sweeper is cleanup only.
Sweeper background task ownership and shutdown lifecycle remain NOT OPENED.
SourceWatcher, MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

### Nếu có finding và sửa

Ghi exact:

```text
finding: file:line + deterministic failure scenario
minimal fix
files changed
new/updated tests
commands/results
remaining limitations
```

Không sửa historical evidence hoặc xóa các limitation đã ghi.

## 6. Definition of Done

Revision 2 được xem là hoàn tất khi:

```text
1. TTL default 300s và TTL-zero semantics được giữ hoặc thay đổi có lý do/evidence.
2. Monotonic expiration không phụ thuộc wall-clock.
3. FileService là fingerprint/source metadata boundary duy nhất.
4. Fingerprint mismatch và expiry không trả cached content cũ.
5. Reload dùng full bounded FileService read và atomic replace.
6. Failed reload không làm sai entry/accounting hoặc bypass cache.
7. Stale reload race được test hoặc limitation được ghi rõ trước khi mở rộng claim.
8. Synchronous sweeper bounded và không bị mô tả thành background lifecycle.
9. Phase 2 hard-cap/accounting/LRU/project isolation vẫn PASS.
10. Phase 1 path, exclusion, UTF-8, checksum và response limits không bị bypass.
11. Không thêm SourceWatcher, MCP, HTTP hoặc daemon behavior.
12. Evidence local targeted/full-suite/ignored/remote được tách rõ.
13. Không claim repository-wide PASS, remote CI PASS hoặc production SLO.
```

## 7. Handoff

Sau khi Revision 2 được review, artifact ổn định để bàn giao Phase 4:

```text
FileService-backed fingerprint contract
TTL/expiration semantics
stale reload and replacement behavior
synchronous bounded sweeper semantics
hard-cap/accounting invariants
known limitation: no event-driven watcher yet
```

Phase 4 mới được mở cho `SourceWatcher` update-if-cached khi modify/create và eviction khi delete/rename. Không trộn watcher implementation vào Revision 2.
