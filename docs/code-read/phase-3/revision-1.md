# Code Read Phase 3 — Revision 1: TTL và freshness

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-2/revision-3.md`, `docs/code-read/plan.md`  
> Trạng thái: **READY TO OPEN — IMPLEMENTATION PLAN**

## 1. Quyết định mở Phase 3

Có. `docs/code-read/report.md` xác nhận Phase 2 basic cache đã ổn định ở targeted scope và sẵn sàng cho implementation Phase 3 riêng:

```text
CodeCache basic hit/miss/accounting/LRU/isolation: PASS (targeted local evidence)
Server AppState ownership: PASS (structural evidence)
Phase 2 basic cache: stable and ready for Phase 3
```

Phase 2 vẫn chưa phải repository-wide PASS:

```text
Full repository: FAIL/PARTIAL
known unrelated failures: mcp_http_isolation, skills_api
ignored: graph_reconciliation, worker_watcher
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Owner có thể mở Phase 3 vì các failure trên không thuộc basic CodeCache và report đã ghi rõ scope. Việc mở Phase 3 không thay đổi classification của full suite.

## 2. Mục tiêu Phase 3

Bổ sung freshness cho cache process-local bằng ba capability:

```text
1. per-entry TTL và expiration metadata;
2. bounded background sweeper để loại bỏ entry hết hạn;
3. fingerprint/stat freshness để không trả cached content sau external edit;
4. stale-race protection giữa file reload và cache update.
```

Phase 3 phải giữ nguyên Phase 2 behavior khi entry còn fresh:

```text
fresh hit -> slice từ full cached content
expired/stale hit -> reload qua FileService -> validate -> atomic replace -> slice
miss -> full bounded FileService read -> insert -> slice
```

Không biến TTL thành persistent cache, không dùng direct filesystem để đọc source, và không mở MCP/HTTP/daemon trong phase này.

## 3. Phạm vi

### 3.1. Trong phạm vi

- Thêm expiration metadata cho `CodeCacheEntry`.
- Chốt TTL config/default, clock abstraction và test-time control.
- Xác định fingerprint/stat contract cho project-relative file.
- Kiểm tra freshness trước khi dùng cached content.
- Reload stale/expired entry qua `FileService`.
- Atomic replace có project/path isolation và accounting/LRU invariants.
- Bounded sweeper không giữ cache mutex qua `.await`.
- Race protection để load cũ không ghi đè content mới hơn.
- Metrics/logging bounded, không chứa source hoặc secret.
- Unit và integration tests đi qua production cache/FileService boundary.

### 3.2. Ngoài phạm vi

```text
SourceWatcher modify/create/delete/rename handling -> Phase 4
MCP capability/catalog/schema/dispatch             -> Phase 5
daemon/bridge cross-process sharing               -> Phase 6
HTTP exposure                                         -> policy riêng
persistent/disk cache                                 -> không làm
per-project quota                                    -> không mở nếu không cần
production SLO/performance claim                     -> không claim
```

Phase 3 không được giả lập watcher bằng polling stat nếu design contract của Phase 4 yêu cầu event-driven update. Sweeper chỉ quản lý expiration; nó không thay thế SourceWatcher.

## 4. Freshness contract phải chốt trước khi code

### 4.1. Entry metadata

Mỗi entry cần có metadata đủ để quyết định hit còn hợp lệ:

```rust
pub struct CodeCacheEntry {
    pub key: CodeCacheKey,
    pub full_content: Arc<[u8]>,
    pub sha256: String,
    pub line_offsets: Arc<[u32]>,
    pub content_bytes: usize,
    pub accounted_bytes: usize,
    pub last_access_sequence: u64,
    pub inserted_at: Instant,
    pub expires_at: Instant,
    pub source_fingerprint: SourceFingerprint,
}
```

Tên field có thể khác, nhưng semantics phải tương đương. Không lưu absolute path trong fingerprint hoặc log nếu không cần thiết.

### 4.2. Clock

Không gọi wall-clock trực tiếp trong logic khó test. Chọn một abstraction rõ ràng:

```text
production clock -> monotonic Instant
tests             -> injectable/fake clock hoặc deterministic deadline
```

TTL không được phụ thuộc vào system time bị chỉnh ngược. Nếu fingerprint cần mtime từ FileService metadata, tách nó khỏi monotonic TTL clock.

### 4.3. TTL policy

Phải ghi rõ:

```text
TTL default
minimum/maximum nếu config thay đổi
TTL = 0 semantics
expired entry xử lý thế nào
sweeper interval
sweeper batch limit
```

Khuyến nghị:

- TTL được cấu hình khi tạo `CodeCache`;
- TTL áp dụng cho từng entry kể từ lúc insert/replace thành công;
- TTL bằng zero nghĩa là entry hết hạn ngay hoặc bị reject theo policy đã chốt, không được ngầm nghĩa “vô hạn”;
- mọi operation đọc đều kiểm tra expiration, sweeper chỉ là cleanup không đồng bộ;
- expired entry không được dùng để trả response dù sweeper chưa chạy.

Nếu chọn semantics khác, phải ghi rõ trong plan, test và report trước khi implementation.

### 4.4. Fingerprint/stat policy

`FileService` phải là boundary để lấy source và metadata được phép. Không dùng `std::fs`, `tokio::fs` hoặc absolute project root trực tiếp trong `code_read`/cache để bypass confinement.

Cần chốt một trong các contract sau:

```text
A. FileService cung cấp metadata/fingerprint cho relative path;
B. FileService cung cấp một freshness/checksum operation project-scoped;
C. Cache chỉ reload qua FileService theo TTL, chưa stat-check ngoài TTL.
```

Nếu mục tiêu là external-edit freshness trước TTL expiry, A hoặc B là bắt buộc. Không tuyên bố fingerprint freshness nếu implementation chỉ biết TTL.

Fingerprint phải phân biệt tối thiểu:

```text
file changed -> fingerprint differs
file deleted/excluded -> safe bounded error and cache eviction/invalid state
same file unchanged -> fingerprint remains stable
```

Không dùng checksum cached của entry làm fingerprint hiện tại; như vậy không thể phát hiện file đã đổi.

## 5. Read flow

### 5.1. Fresh hit

```text
1. normalize/validate request theo Phase 1.
2. tạo (project_id, normalized_relative_path) key.
3. lookup entry.
4. kiểm tra expiration.
5. kiểm tra fingerprint theo contract đã chốt.
6. nếu fresh, cập nhật LRU/access metadata.
7. slice từ full_content.
8. trả response.
```

Không giữ mutex qua fingerprint/FileService async operation. Snapshot entry và generation/version phải an toàn khi lock được thả.

### 5.2. Expired hoặc stale entry

```text
1. đánh dấu entry cần reload hoặc lấy generation snapshot.
2. thả cache lock.
3. đọc full file qua FileService.
4. validate UTF-8, checksum, line metadata và bounds như Phase 1.
5. lấy fingerprint mới.
6. atomic replace nếu generation/source state vẫn phù hợp.
7. nếu entry mới hơn đã được commit, không ghi đè bằng load cũ.
8. slice từ entry mới nhất.
```

Không trả stale content chỉ vì reload đang chạy. Không bypass cache khi reload thất bại. Error phải giữ semantics Phase 1 và không leak source/secrets.

### 5.3. Missing/deleted/excluded source

Nếu freshness check hoặc reload xác nhận file không còn tồn tại hoặc bị loại trừ:

```text
-> evict/invalidate entry theo policy
-> trả bounded FileService/domain error
-> không trả cached content cũ như current
```

Không coi watcher behavior đã hoàn tất; Phase 4 vẫn chịu trách nhiệm event-driven eviction/update.

## 6. Stale-race protection

Phải có test cho ít nhất các race sau:

```text
A. Request 1 reload file version A chậm.
B. Request 2 reload/commit file version B nhanh hơn.
C. Request 1 hoàn tất sau không được overwrite B bằng A.
```

Và:

```text
- expired old entry không thắng entry mới đã commit;
- replace giữ đúng bytes_used/accounting;
- project A không dùng generation của project B;
- eviction không làm snapshot đang dùng bị dangling;
- cùng key không tạo response partial.
```

Có thể dùng per-key generation, compare-and-swap token, singleflight hoặc cơ chế tương đương. Chọn cơ chế nhỏ nhất phù hợp code hiện tại và ghi invariant trong comment song ngữ.

## 7. Sweeper

Sweeper là bounded cleanup task, không phải correctness path duy nhất.

Yêu cầu:

```text
- chạy theo interval cấu hình;
- mỗi tick xử lý bounded số entry;
- evict expired entries theo cùng accounting/LRU lock path;
- không giữ lock qua await;
- shutdown không leak task;
- không panic nếu cache đã drop hoặc task bị cancel;
- không ghi raw source/path nhạy cảm.
```

Read path vẫn phải tự reject expired entry nếu sweeper chưa chạy. Test cần chứng minh expiration có hiệu lực không phụ thuộc timing của sweeper.

Nếu AppState hiện chưa có lifecycle cho background task, thiết kế handle rõ ràng:

```text
CodeCache owner -> sweeper task/handle -> explicit shutdown hoặc process-scoped lifecycle
```

Không spawn task detached không thể test hoặc shutdown mà không ghi rõ giới hạn.

## 8. Bảo toàn Phase 1/2 invariants

Mọi code change phải giữ:

```text
FileService là source-read boundary
(project_id, normalized_relative_path) là cache key
MAX_CACHE_BYTES = 524_288_000
bytes_used <= hard cap
full-file entry, không excerpt cache
LRU/accounting atomic
path/exclusion/UTF-8/checksum/response bounds
legacy read() uncached compatibility
server-aware path dùng AppState-owned Arc<CodeCache>
```

TTL/fingerprint không được dùng để bypass authorization. Cache key không phải authorization. Không nhận `project_id` mới từ caller để thay thế trusted scope.

## 9. Tests bắt buộc

### 9.1. Unit

```text
- fresh entry hit trước expiry;
- expired entry không trả content cũ;
- TTL zero theo policy đã chốt;
- fake clock/monotonic deadline;
- sweeper evict expired entry theo batch limit;
- accounting đúng sau expiry/eviction/replace;
- fingerprint unchanged giữ hit;
- fingerprint changed buộc reload;
- missing/excluded source evict/invalidate an toàn;
- stale reload race không overwrite entry mới;
- project isolation qua fingerprint/generation.
```

### 9.2. Integration

Dùng production `FileService` và project-scoped fixture:

```text
1. read file để populate cache.
2. thay đổi file qua FileService/test seam được phép.
3. xác minh request không trả cached version sau freshness boundary.
4. xác minh response mới có checksum/content đúng.
5. xác minh project B không ảnh hưởng project A.
6. xác minh file delete/exclusion không trả stale source.
```

Không dùng direct filesystem trong live acceptance test để bypass FileService. Nếu cần điều khiển fingerprint hoặc delay, thêm seam ở boundary có kiểm soát, không monkey-patch raw filesystem.

### 9.3. Regression

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm `AppState` hoặc Phase 1 handoff, chạy thêm các targeted suites tương ứng. Full suite phải tiếp tục báo riêng passed/failed/ignored; không gán `mcp_http_isolation` hoặc `skills_api` cho Phase 3 nếu không chạm module đó.

## 10. Observability và security

Có thể thêm metrics bounded:

```text
cache_fresh_hits
cache_expired_hits
cache_fingerprint_stale_hits
cache_reload_successes
cache_reload_failures
cache_expirations
cache_sweeper_evictions
cache_stale_race_discards
```

Không log:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
absolute project root
full sensitive filename
```

Metrics phải giữ project scope an toàn và không biến path/source thành dữ liệu telemetry không bounded.

## 11. Definition of Done

Phase 3 Revision 1 implementation plan chỉ được coi là hoàn tất khi:

```text
1. TTL default/config và exact semantics được ghi rõ.
2. Clock/test-time strategy không phụ thuộc wall-clock flaky.
3. Entry có expiration metadata và freshness contract rõ ràng.
4. Fresh hit dùng cache; expired/stale hit không trả content cũ.
5. Fingerprint/stat freshness chỉ được claim khi có FileService-backed evidence.
6. Reload stale dùng full bounded FileService read.
7. Stale race không cho load cũ overwrite entry mới.
8. Sweeper bounded, testable, shutdown-aware và không giữ lock qua await.
9. Hard-cap/accounting/LRU/project isolation của Phase 2 vẫn PASS.
10. Phase 1 path, exclusion, UTF-8, checksum và response limits không bị bypass.
11. Legacy read() và server-aware read_with_cache boundary vẫn rõ.
12. Không thêm SourceWatcher, MCP, HTTP hoặc daemon behavior.
13. Validation report phân biệt targeted local, full suite, ignored và remote CI.
14. Không claim production SLO hoặc repository-wide PASS.
```

## 12. Handoff tiếp theo

Sau Phase 3, artifact cần bàn giao cho Phase 4:

```text
TTL/expiration API
freshness/fingerprint contract
reload and stale-race generation semantics
expired-entry eviction semantics
sweeper lifecycle and shutdown behavior
metrics/error boundaries
```

Phase 4 sẽ nối `SourceWatcher` để update-if-cached khi modify/create và evict khi delete/rename. Phase 4 không được phải đoán lại semantics freshness đã chốt ở Phase 3.
