# Code Read Phase 4 — Revision 1: SourceWatcher và cache invalidation

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-3/revision-4.md`, `docs/code-read/plan.md`  
> Trạng thái: **READY TO OPEN — IMPLEMENTATION PLAN**

## 1. Quyết định mở Phase 4

Có. `docs/code-read/report.md` xác nhận Phase 3 final gate đã PASS ở targeted local scope và artifact đủ ổn định để mở kế hoạch SourceWatcher:

```text
TTL default/zero semantics: PASS
monotonic expiration: PASS
FileService-backed fingerprint: PASS
full bounded stale/expired reload: PASS
hard-cap/accounting/LRU/isolation: preserved
synchronous bounded sweeper: PASS/TESTABLE
Phase 3: ready for Phase 4 handoff
```

Việc mở Phase 4 không thay đổi các giới hạn evidence:

```text
full repository: FAIL/PARTIAL (`mcp_http_isolation`, `skills_api`)
ignored tests: separate, not PASS
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

## 2. Mục tiêu Phase 4

Nối `SourceWatcher` với `CodeCache` để xử lý event-driven invalidation/update trong cùng server process:

```text
modify/create -> update-if-cached
 delete        -> evict cached entry
 rename        -> evict old identity + handle new identity explicitly
```

Phase 4 phải tái sử dụng freshness contract của Phase 3, không thay đổi semantics TTL/fingerprint đã chốt. Watcher event là trigger cho cache maintenance; nó không tự động chứng minh MCP/API visibility hoặc indexing publication.

## 3. Phạm vi và boundary

### 3.1. Trong phạm vi

- Xác định `SourceWatcher` event contract và event-to-cache mapping.
- Dùng project-scoped normalized relative paths để tìm cache key.
- Update cached full content khi file modify/create và entry đang được cache.
- Evict khi file delete.
- Xử lý rename với old/new identity, ordering và failure policy.
- Bảo vệ event stale/out-of-order không ghi đè content mới hơn.
- Giữ TTL, fingerprint, hard-cap, accounting, LRU và project isolation.
- Đảm bảo watcher không đọc source bằng raw filesystem ngoài boundary được phép.
- Test event ordering, duplicate/coalesced events, missing source và failed refresh.
- Ghi rõ lifecycle, shutdown và error handling của watcher/cache integration.

### 3.2. Ngoài phạm vi

```text
MCP capability/catalog/schema/dispatch -> Phase 5
daemon/bridge cross-process sharing  -> Phase 6
HTTP exposure                         -> policy riêng
persistent/disk cache                 -> không làm
indexing/reconciliation/publication   -> không claim từ cache event
production SLO                        -> không claim
```

Không dùng Phase 4 để sửa unrelated `mcp_http_isolation` hoặc `skills_api`. Không biến watcher event thành bằng chứng rằng parser, index, graph hoặc search API đã cập nhật.

## 4. Event contract phải chốt trước khi code

### 4.1. Event identity

Mỗi event phải cung cấp đủ scope và identity:

```rust
pub struct SourceEvent {
    pub project_id: u64,
    pub kind: SourceEventKind,
    pub path: String,
    pub previous_path: Option<String>,
    pub sequence: Option<u64>,
    pub fingerprint: Option<FileFingerprint>,
}
```

Tên field có thể khác, nhưng semantics phải tương đương. Event path phải được normalize và validate theo project boundary trước khi cache lookup/update.

Không dùng absolute path làm cache authorization. Không map event chỉ bằng basename hoặc filename.

### 4.2. Event kinds

Chốt mapping tối thiểu:

```text
Create(path)       -> load/update path if cache policy allows
Modify(path)       -> reload full file if entry is cached
Delete(path)       -> evict path key
Rename(old, new)   -> evict old; update new only with authoritative new identity
```

Nếu watcher chỉ phát `Modify` mà không có source readable, không được ghi partial bytes vào cache. Chọn policy rõ ràng:

```text
reload through FileService
or evict on reload failure
```

Không fallback về cached old content như current sau delete/exclusion hoặc refresh failure theo policy đã chốt.

### 4.3. Cached-only update policy

Phase 4 không cần preload mọi file vào cache. Update-if-cached nghĩa là:

```text
cache miss + watcher event -> không bắt buộc tạo entry mới
cache hit + valid modify/create -> refresh/replace entry
uncached path -> event có thể chỉ ghi metric/skip
```

Nếu chọn preload, phải có bounded policy, capacity handling và evidence riêng; không tự phát sinh vì watcher nhận event.

## 5. Read/write boundary và concurrency

### 5.1. FileService boundary

Watcher/cache integration phải dùng FileService cho source read, fingerprint, path confinement và exclusion policy. Không thêm:

```text
std::fs::read / metadata trực tiếp
 tokio::fs trực tiếp trong watcher để bypass FileService
absolute project-root joins
```

Nếu watcher backend cung cấp absolute OS path, phải chuyển qua trusted project mapping và normalized relative path trước khi chạm cache. Không đưa raw absolute path vào key, response, log hoặc error.

### 5.2. Không giữ lock qua await

Flow modify/create nên là:

```text
1. normalize event và tạo project-safe key.
2. kiểm tra cache entry/generation dưới lock ngắn.
3. nếu không cached, skip theo cached-only policy.
4. snapshot generation/fingerprint rồi thả lock.
5. đọc full bounded source qua FileService.
6. validate checksum/UTF-8/line metadata/limits.
7. atomic replace nếu event và generation vẫn hợp lệ.
8. cập nhật TTL/fingerprint/LRU/accounting.
```

Không giữ mutex qua FileService `.await`. Không publish partial entry. Failed refresh phải giữ accounting và entry state nhất quán.

### 5.3. Stale/out-of-order events

Phải có policy cho event ordering:

```text
sequence/generation có -> discard event cũ hơn
sequence không có       -> dùng fingerprint/last-observed state hoặc conservative eviction
duplicate event         -> idempotent
```

Event cũ không được overwrite entry đã refresh bằng event mới hơn. Nếu không thể chứng minh ordering, policy an toàn là evict thay vì giữ content không chắc chắn.

## 6. Modify/create behavior

### 6.1. Modify

Khi có cached entry:

```text
Modify event
  -> FileService full bounded read
  -> Phase 1 validation
  -> current fingerprint
  -> atomic replace full entry
  -> preserve hard-cap/accounting/LRU/TTL semantics
```

Nếu file vượt single-file limit, bị excluded, missing hoặc capacity reject:

```text
-> không insert partial content
-> evict/invalidate theo policy
-> bounded error/metric
-> không trả stale entry như current
```

Watcher failure không được âm thầm báo thành successful cache update.

### 6.2. Create

Create chỉ update cache nếu cache entry đã tồn tại hoặc policy explicitly cho phép preload. Khi create event không có cached entry, cached-only default là skip an toàn; lần đọc sau sẽ đi qua Phase 3 miss/freshness flow.

Không để create event từ project A tạo/hit entry của project B có cùng path.

## 7. Delete và rename behavior

### 7.1. Delete

```text
Delete(project_id, path)
  -> normalize trusted path
  -> evict exact (project_id, normalized_path) key
  -> update accounting/LRU state atomically
  -> no stale fallback
```

Delete phải idempotent. Xóa một project không được evict cache entry cùng path của project khác.

### 7.2. Rename

Rename cần identity policy rõ ràng:

```text
old key = (project_id, normalize(previous_path))
new key = (project_id, normalize(path))
```

Minimum safe behavior:

```text
1. evict old key;
2. không chuyển nguyên entry cũ sang new key chỉ vì rename;
3. update new key chỉ khi FileService xác nhận source mới và policy cho phép;
4. nếu event thiếu old/new identity, evict entry liên quan hoặc reject bounded event.
```

Không dùng path similarity để suy ra content identity. Không claim rename đã cập nhật index/graph/relation.

## 8. TTL/fingerprint integration

Watcher update phải tạo entry metadata hợp lệ:

```text
inserted_at/expires_at theo Phase 3 clock/TTL
source_fingerprint từ FileService
sha256 và line_offsets từ full content
accounted_bytes theo Phase 2 policy
```

Watcher event không được bỏ qua fingerprint hoặc làm entry “vĩnh viễn”. Read path vẫn phải kiểm tra TTL/fingerprint như Phase 3.

Nếu watcher event đến trong lúc stale read reload đang chạy, phải có generation/CAS policy để chỉ content mới hợp lệ được commit. Event không được làm load cũ overwrite update mới hơn.

## 9. Lifecycle và failure handling

Chốt watcher ownership trước implementation:

```text
who owns watcher task
how events are delivered
how cache receives events
how cancellation/shutdown works
what happens on watcher backend error
what happens on FileService refresh error
```

Không spawn detached task không thể cancel/test. Nếu SourceWatcher đã có lifecycle owner, tích hợp cache bằng handle/channel rõ ràng. Nếu chưa có, bổ sung lifecycle nhỏ nhất nhưng không trộn daemon bridge.

Failure rules:

```text
watcher backend error -> surfaced/recorded, not silent success
refresh error         -> no partial update; conservative eviction/invalidation
shutdown              -> stop event consumption cleanly; no use-after-drop
duplicate event       -> idempotent
```

## 10. Tests bắt buộc

### 10.1. Unit/cache event tests

```text
- modify cached entry updates full content and checksum;
- create cached entry follows selected policy;
- create uncached path does not unexpectedly preload;
- delete evicts exact project/path key;
- delete is idempotent;
- rename evicts old key and applies new-key policy;
- duplicate events are idempotent;
- stale event cannot overwrite newer event;
- event from project A cannot affect project B;
- refresh failure leaves no partial entry and correct accounting;
- oversized/excluded refresh follows bounded rejection policy.
```

### 10.2. Integration/FileService tests

Dùng production `SourceWatcher` và `FileService` path nếu available:

```text
1. populate cache through code_read.
2. trigger modify/create/delete/rename event through watcher production path.
3. await deterministic event acknowledgment, not arbitrary sleep only.
4. read via code_read.
5. assert content/checksum/eviction and project isolation.
```

Không dùng direct filesystem để biến test thành bypass boundary. Nếu watcher backend yêu cầu OS event, ghi rõ in-process/subprocess evidence và limitation.

### 10.3. Regression validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu SourceWatcher chạm search/index path, chạy targeted suites tương ứng. Full suite phải tách passed/failed/ignored; không gọi ignored watcher test là PASS nếu vẫn bị `#[ignore]`.

## 11. Observability và security

Metrics bounded có thể gồm:

```text
watcher_events_received
watcher_events_skipped_uncached
watcher_cache_updates
watcher_cache_evictions
watcher_stale_events_discarded
watcher_refresh_failures
watcher_backend_failures
```

Không log:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
absolute project root
unbounded sensitive paths
```

Log/metric chỉ nên chứa event kind, bounded byte counts, safe project identifier và reason code.

## 12. Definition of Done

Phase 4 Revision 1 implementation plan chỉ PASS khi:

```text
1. SourceWatcher event contract và project/path normalization được chốt.
2. Modify/create/delete/rename mapping có semantics rõ ràng.
3. Cached-only update policy không preload unbounded files.
4. Mọi source/fingerprint read qua FileService.
5. Modify/create update là full-file atomic replace với Phase 3 metadata.
6. Delete evict đúng project/path và idempotent.
7. Rename không chuyển content chỉ dựa trên path similarity.
8. Out-of-order/duplicate events không overwrite content mới hơn.
9. Lock không giữ qua async FileService read.
10. Failed refresh không tạo partial entry, stale fallback hoặc accounting corruption.
11. TTL, fingerprint, hard-cap, LRU và project isolation vẫn được giữ.
12. Watcher lifecycle, cancellation, shutdown và backend errors có owner/policy rõ.
13. Tests chứng minh production watcher/FileService path ở mức evidence được tuyên bố.
14. Không claim indexing, graph, MCP, HTTP, daemon, remote CI hoặc production SLO.
15. Known unrelated full-suite failures và ignored tests vẫn được báo riêng.
```

## 13. Handoff

Sau Phase 4, artifact bàn giao cho Phase 5/6 gồm:

```text
SourceWatcher event contract
modify/create update-if-cached semantics
delete eviction semantics
rename old/new identity policy
event ordering/generation policy
watcher/cache lifecycle and shutdown behavior
FileService boundary and error policy
integration evidence limitations
```

Phase 5 mới mở MCP registration/catalog/schema/dispatch. Phase 6 mới mở daemon/bridge cho cross-process shared-cache semantics. Watcher event không tự chứng minh code index, graph publication hoặc API visibility.
