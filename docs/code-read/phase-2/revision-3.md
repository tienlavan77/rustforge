# Code Read Phase 2 — Revision 3

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-2/revision-2.md`  
> Trạng thái: **HANDOFF REVIEW — PHASE 2 BASIC CACHE ĐÃ PASS Ở TARGETED SCOPE**

## 1. Kết luận từ report hiện tại

Phase 2 Revision 2 đã đóng các semantics chính của CodeCache:

```text
capacity unit: binary MiB
MAX_CACHE_BYTES: 524_288_000
accounting: content + line metadata + key bytes + entry metadata
replace: old accounting removed before new entry commit
rejected insert: no partial entry and no bypass response
empty file: complete cache entry
snapshot: Arc content readable after eviction
full-file retention: second range served from same full entry
```

Evidence hiện tại:

```text
cargo fmt --check                         PASS
cargo test --lib code_read ...             PASS — 10 passed, 0 failed, 0 ignored
cargo test --test code_read ...            PASS — 6 passed, 0 failed, 0 ignored
git diff --check                           PASS
```

Report cũng đã ghi rõ boundary quan trọng:

```text
AppState owns one Arc<CodeCache> per server process: PASS (structural evidence)
server-aware callers use read_with_cache: required
legacy read(): explicitly uncached for compatibility
production code_read adapter cache usage: NOT OPENED
TTL/fingerprint/watcher/MCP/HTTP/daemon: NOT OPENED
full repository: FAIL/PARTIAL due known unrelated failures
```

Revision 3 không được mở rộng thành Phase 3 hoặc adapter integration. Mục tiêu là chốt handoff Phase 2 trung thực và chỉ sửa code nếu phát hiện regression trực tiếp của basic cache.

## 2. Hướng dẫn review và coding

### 2.1. Giữ rõ ranh giới cached và uncached API

`read()` legacy đang được report ghi nhận là uncached để giữ compatibility. Không đổi behavior hoặc public signature chỉ để làm cho mọi caller đều đi qua cache.

Phải duy trì invariant:

```text
legacy read()             -> uncached compatibility path
server-aware read path   -> read_with_cache(AppState-owned Arc<CodeCache>)
```

Nếu trong tương lai có production adapter cho `code_read`, adapter đó phải được thiết kế ở phase riêng và phải nhận shared AppState/cache dependency. Không tạo cache mới trong adapter, không dùng process-local singleton ngoài lifecycle của server.

Không được viết report rằng “mọi code_read request đều cached”; claim đúng hiện tại chỉ là server-aware callers dùng cache, còn legacy compatibility path vẫn uncached.

### 2.2. Không sửa adapter hoặc MCP trong Revision 3

Không mở các file hoặc behavior sau chỉ để hoàn tất Phase 2:

```text
MCP capability/catalog/schema/dispatch
HTTP code_read route
CLI/MCP adapter wiring chưa có trong scope
cross-process daemon/bridge sharing
```

Các việc này thuộc Phase 5/6 hoặc policy riêng. Nếu phát hiện một caller thật sự được tuyên bố server-aware nhưng không dùng `read_with_cache`, ghi finding cụ thể theo `file:line`, caller, expected path và actual path; chỉ sửa nếu đó là regression của Phase 2 wiring và có test production-path phù hợp.

### 2.3. Giữ hard-cap và accounting invariants

Không thay đổi policy đã được xác nhận:

```text
MAX_CACHE_BYTES = 524_288_000
single-file limit <= Phase 1 full-read limit
bytes_used <= MAX_CACHE_BYTES
bytes_used == tổng accounting của live entries
```

Mọi thay đổi trong `CodeCache` phải kiểm tra lại:

- insert entry mới;
- replace cùng key;
- eviction nhiều entry;
- reject oversized/capacity;
- empty file;
- project/path key isolation;
- snapshot content sau eviction.

Không account riêng excerpt thay vì full file. Không trả source trực tiếp khi insert thất bại. Không để error path giữ partial entry hoặc làm sai `bytes_used`.

### 2.4. Giữ full-file semantics

Cache miss phải hoàn tất theo thứ tự:

```text
FileService full bounded read
  -> validate content/checksum/line metadata
  -> insert complete entry
  -> slice requested range
  -> response
```

Cache hit phải slice từ cùng `full_content`. Không thêm cache excerpt hoặc một line-range cache riêng trong Revision 3.

Nếu sửa helper slicing, hit và miss phải dùng chung một implementation để không tạo khác biệt về:

- start/end line;
- file cuối không có newline;
- UTF-8-safe output truncation;
- total_lines;
- response-byte limit.

### 2.5. Giữ concurrency và lock boundary

Các invariant đã được report xác nhận phải tiếp tục giữ:

```text
cache mutex không giữ qua async FileService read
snapshot Arc vẫn đọc được sau eviction
insert/replace accounting atomic
không có partial entry
```

Không tối ưu hóa bằng cách giữ lock trong `.await`. Không thêm singleflight, TTL, generation hoặc freshness field trong revision này trừ khi có reproduction rõ ràng cho correctness bug thuộc basic cache.

Nếu phát hiện race thực tế, ghi minimal reproduction trước khi sửa:

```text
project_id
normalized path
request sequence/concurrency
expected state
actual state
accounting trước/sau
```

### 2.6. Giữ FileService và project boundary

Mọi cache miss vẫn phải đọc source qua `FileService`. Cache key phải luôn gồm:

```text
(project_id, normalized_relative_path)
```

Không dùng absolute path làm authorization hoặc key chính. Không cho project A hit entry của project B vì path trùng. Không thay đổi path confinement, exclusion policy, UTF-8, checksum hoặc bounded-read behavior của Phase 1.

Cache hit không phải freshness proof. Trước Phase 3, không được claim rằng cache tự phát hiện file đã bị sửa trên disk.

## 3. Tests và validation

### 3.1. Chỉ thêm test nếu có gap thật

Targeted tests đã đủ evidence cho basic cache. Không lặp lại test chỉ để tăng số lượng PASS. Chỉ bổ sung nếu code change tạo regression hoặc thiếu một invariant được report tuyên bố.

Nếu cần test bổ sung, ưu tiên:

```text
- server-aware caller nhận đúng Arc<CodeCache> từ AppState;
- legacy read() vẫn giữ behavior uncached;
- replace/reject không làm sai bytes_used;
- project A/B cùng path vẫn tách biệt;
- range thứ hai vẫn đọc từ full entry;
- snapshot content vẫn hợp lệ sau eviction.
```

Test phải đi qua production boundary phù hợp; không dùng direct filesystem để bypass FileService trong integration test.

### 3.2. Validation khi có code change

Chạy tối thiểu các lệnh phù hợp với file đã thay đổi:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thay đổi chạm Phase 1 handoff, chạy thêm:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Nếu chạy all-targets, báo riêng:

```text
passed
failed
ignored
known unrelated failures
```

Không đổi classification hiện tại thành repository-wide PASS. Hai failure đã biết là:

```text
mcp_http_isolation
skills_api
```

Hai ignored test cũng không được tính là PASS:

```text
graph_reconciliation::migration_up_down_and_atomic_retry
worker_watcher::live_worker_invalidates_tests_relation_after_endpoint_modify
```

## 4. Không claim ngoài evidence

Không được ghi hoặc suy luận rằng Phase 2 đã cung cấp:

```text
TTL hoặc background sweeper
fingerprint/stat freshness
external-edit invalidation
SourceWatcher update/eviction
MCP registration hoặc schema
HTTP exposure
cross-process cache sharing
remote CI PASS
production SLO
```

Evidence hiện tại chỉ chứng minh CodeCache basic trong một server process ở targeted local scope.

## 5. Cập nhật report sau revision

### Nếu không có code change

Thêm section ngắn vào `docs/code-read/report.md`:

```text
## Phase 2 Revision 3 handoff

Revision 3 reviewed the existing targeted evidence and made no production-code change.
The basic CodeCache gate remains PASS at targeted local scope.
The legacy read() path remains explicitly uncached for compatibility; server-aware callers use the AppState-owned read_with_cache path.
Production adapter cache usage remains NOT OPENED.
TTL/fingerprint/watcher/MCP/HTTP/daemon remain NOT OPENED.
Repository-wide acceptance remains FAIL/PARTIAL due known unrelated failures.
Remote CI and production SLO remain NOT VERIFIED/NOT CLAIMED.
```

Giữ nguyên các historical sections; không sửa các số liệu cũ để làm report ngắn hơn.

### Nếu phát hiện regression

Ghi chính xác:

```text
finding: file:line + failure scenario
minimal fix
files changed
new/updated tests
command results
remaining limitations
```

Chỉ gọi Revision 3 là fixed sau khi targeted test chứng minh behavior qua production path.

## 6. Definition of Done

Revision 3 hoàn tất khi:

```text
1. Basic CodeCache targeted gate vẫn PASS.
2. Cached và uncached API boundary được ghi rõ, không overclaim.
3. Server-aware path tiếp tục dùng AppState-owned Arc<CodeCache>.
4. Legacy read() compatibility không bị phá.
5. Full-file, project isolation, hard-cap, accounting và LRU semantics không bị thay đổi sai.
6. FileService vẫn là source-read boundary.
7. Không thêm TTL/fingerprint/watcher/MCP/HTTP/daemon behavior.
8. Validation evidence phân biệt targeted, full-suite, ignored và remote CI.
9. Report giữ trạng thái repository-wide FAIL/PARTIAL.
10. Phase 3 handoff có thể bắt đầu riêng cho TTL/fingerprint freshness.
```

## 7. Handoff

Sau Revision 3, Phase 2 được xem là ổn định ở targeted scope. Phase tiếp theo nên mở riêng:

```text
Phase 3 -> per-entry TTL, sweeper, fingerprint/stat freshness và stale-race policy
Phase 4 -> SourceWatcher update-if-cached và delete/rename eviction
Phase 5 -> MCP registration/catalog/schema/dispatch
Phase 6 -> daemon/bridge cho shared-cache semantics giữa process
```

Không dùng Revision 3 để giả lập hoặc trộn các behavior trên vào CodeCache basic.
