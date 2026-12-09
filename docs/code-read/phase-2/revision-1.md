# Code Read Phase 2 — Revision 1: CodeCache cơ bản

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/plan.md`, `docs/code-read/phase-1/revision-7.md`  
> Trạng thái: **IMPLEMENTATION PLAN — chưa triển khai code**  
> Điều kiện mở: Phase 1 targeted handoff đã PASS; owner đã chấp nhận các known unrelated failures của full suite.

## 1. Mục tiêu

Bổ sung `CodeCache` dùng chung cho `code_read` trong `forgerust-server`, với behavior cơ bản:

```text
code_read MISS
  -> FileService đọc toàn bộ file có giới hạn
  -> tạo cache entry chứa full content
  -> insert thành công vào cache
  -> cắt excerpt
  -> trả response

code_read HIT
  -> lấy full content từ cache
  -> cắt excerpt
  -> trả response
```

Phase 2 chỉ xây dựng cache ownership, key, full-file population, hit/miss, byte accounting và capacity eviction. Không mở freshness/TTL/watcher/MCP registration trong phase này.

## 2. Điều kiện và phạm vi

### 2.1. Đã có từ Phase 1

Các contract sau được coi là ổn định và không được phá vỡ:

- `ReadCodeRequest`.
- `ReadCodeResponse`.
- `modules::tools::code_read::read()`.
- `FileService::read_file_bounded`.
- normalized project-relative path.
- actual SHA-256 và `stale_against_expected`.
- line range, UTF-8 và response-byte limits.
- project isolation và exclusion policy.
- production `code_search -> code_read` handoff.

### 2.2. Trong phạm vi Phase 2

1. Tạo `CodeCache` domain/service dùng chung.
2. Đặt một instance trong shared `forgerust-server` state/AppState.
3. Key có cả `project_id` và normalized relative path.
4. Cache miss đọc full file qua FileService trước khi trả response.
5. Cache hit cắt excerpt từ full cached content.
6. Tổng capacity cứng 500 MB.
7. Byte accounting theo full content và cache metadata/index.
8. LRU eviction khi insert vượt capacity.
9. Max single-file size nhỏ hơn tổng capacity.
10. Atomic insert/replace và concurrency guard cơ bản.
11. Test project isolation, hit/miss, capacity và no-bypass behavior.

### 2.3. Ngoài phạm vi

```text
TTL và background sweeper                 -> Phase 3
fingerprint/stat freshness                -> Phase 3
stale race protection nâng cao            -> Phase 3
SourceWatcher update/eviction              -> Phase 4
MCP capability/catalog/schema/dispatch    -> Phase 5
daemon/bridge client integration          -> Phase 6
HTTP exposure                             -> quyết định riêng
per-project quota nâng cao                -> phase sau nếu chưa cần cho 500 MB gate
persistent/disk cache                     -> không làm
```

Không được claim Phase 2 đã bảo đảm cache freshness sau external file edit; lúc này watcher và fingerprint chưa mở.

## 3. Kiến trúc

```text
forgerust-server process
  AppState
    └── Arc<CodeCache>
          ├── project A / file x
          ├── project A / file y
          ├── project B / file x
          └── project N / file z

code_read domain
  -> CodeCache lookup
  -> FileService on miss
  -> CodeCache insert full file
  -> excerpt slicing
  -> ReadCodeResponse
```

### 3.1. Ownership

- `CodeCache` phải được khởi tạo một lần trong lifecycle của `forgerust-server`.
- Request handlers nhận `Arc<CodeCache>` từ shared state.
- Không tạo cache mới trong mỗi request, mỗi tool call hoặc mỗi project handler.
- Không đặt cache chỉ trong `code_read.rs` dưới dạng process-local singleton không được server lifecycle quản lý.
- Nếu một binary/process hiện chưa có `AppState` dùng chung, coder phải bổ sung wiring nhỏ nhất để mọi code-read request trong cùng server dùng cùng instance.

Phương án A vẫn có giới hạn transport: các MCP stdio process độc lập chưa dùng chung cache. Phase 2 không được giả vờ giải quyết daemon bridge; cross-process sharing thuộc Phase 6.

### 3.2. Cache key

```rust
pub struct CodeCacheKey {
    pub project_id: u64,
    pub normalized_relative_path: String,
}
```

Invariant:

```text
(project A, src/lib.rs) != (project B, src/lib.rs)
```

- Key path phải là output normalized của Phase 1.
- Không dùng absolute path làm key.
- Không dùng riêng path, checksum hoặc filename.
- Không nhận `project_id` mới từ agent để thay thế session/context đã bind; cache chỉ nhận project scope trusted từ domain caller.

### 3.3. Cache entry

```rust
pub struct CodeCacheEntry {
    pub key: CodeCacheKey,
    pub full_content: Arc<[u8]>,
    pub sha256: String,
    pub line_offsets: Arc<[u32]>, // hoặc cấu trúc tương đương bounded
    pub content_bytes: usize,
    pub accounted_bytes: usize,
    pub last_access_sequence: u64,
}
```

Phase 2 chưa cần `expires_at`, `fingerprint`, watcher generation hoặc cache TTL. Không thêm các field này rồi claim chúng đã có semantics; để Phase 3/4 thiết kế chính thức.

`line_offsets` được phép dùng để slice nhanh, nhưng không được thay thế full content. Full bytes phải tồn tại trong entry cho toàn bộ file.

## 4. Luồng read chi tiết

### 4.1. Cache miss

```text
1. code_read normalize/validate path theo Phase 1.
2. Tạo CodeCacheKey(project_id, normalized_path).
3. Lookup cache.
4. Nếu miss, gọi FileService::read_file_bounded(project_id, path, MAX_FULL_FILE_BYTES).
5. Validate UTF-8, checksum và line metadata như Phase 1.
6. Tạo entry chứa toàn bộ bytes file.
7. Reserve capacity/evict entry cũ nếu cần.
8. Atomic insert entry.
9. Chỉ sau insert thành công mới slice excerpt và trả response.
```

Nếu file vượt `MAX_FULL_FILE_BYTES`, trả lỗi bounded. Không đọc partial rồi trả response và không bypass cache.

Nếu cache không thể reserve vì file lớn hơn capacity hoặc không thể evict đủ entry, trả `cache_capacity_exceeded`/shared AppError tương đương. Không trả source ngoài cache.

### 4.2. Cache hit

```text
1. Tạo cùng key sau normalize.
2. Lấy entry snapshot an toàn.
3. Dùng full_content đã cache để tính excerpt.
4. Dùng checksum/line metadata của entry cho response.
5. Cập nhật LRU access metadata.
6. Trả response với cache_hit=true chỉ khi response contract đã được mở rộng rõ ràng.
```

Nếu Phase 1 `ReadCodeResponse` chưa có `cache_hit`, không tự ý đổi public contract chỉ cho metrics; có thể ghi metric nội bộ hoặc bổ sung field theo migration/test contract riêng. Không trả fingerprint freshness trong Phase 2.

### 4.3. Concurrent miss

Hai request cùng key không được làm hỏng accounting hoặc trả entry thiếu full content.

Chọn một cơ chế và ghi rõ trong implementation:

- per-key singleflight/load guard; hoặc
- double-check sau khi FileService read, với atomic insert/replace và accounting lock.

Không giữ cache lock trong lúc FileService thực hiện disk/database lookup. Không giữ lock qua `.await` nếu cache API async.

## 5. Capacity và eviction

### 5.1. Hard limit

```text
TOTAL_CACHE_BYTES = 500 * 1024 * 1024
```

Capacity phải là hard limit:

```text
bytes_used <= TOTAL_CACHE_BYTES
```

Accounting phải bao gồm tối thiểu:

```text
full_content bytes
line_offsets/index bytes
key/path metadata
entry metadata
```

Nếu implementation chỉ account content, phải ghi rõ đó là policy được chọn và chứng minh tổng allocation phụ trợ vẫn có bounded limit; khuyến nghị account tất cả memory cache-owned.

### 5.2. Max single file

Đặt `MAX_SINGLE_FILE_BYTES` nhỏ hơn 500 MB, mặc định tương thích `MAX_FULL_FILE_BYTES = 8 MiB` của Phase 1 hoặc config bounded tương đương.

- File lớn hơn single-file limit: reject trước insert.
- Không cho một file chiếm toàn bộ cache.
- Không giảm `MAX_FULL_FILE_BYTES` trong code-read theo cách phá Phase 1 contract nếu chưa cập nhật plan/report.

### 5.3. LRU

Khi insert mới vượt capacity:

```text
1. Evict least-recently-used entries đủ để reserve entry mới.
2. Cập nhật bytes_used atomically.
3. Insert full entry.
4. Assert bytes_used <= 500 MB.
```

- Không evict entry khác project chỉ vì path trùng mà không theo LRU/capacity policy.
- Không evict đang được response snapshot sử dụng.
- Không log raw source khi eviction.
- Nếu entry không thể insert sau eviction, trả bounded cache capacity error và không bypass.

Per-project quota chưa bắt buộc trong Revision 1, nhưng key isolation và global capacity là bắt buộc. Có thể thêm soft quota nếu không làm thay đổi global LRU semantics.

## 6. Tích hợp với `code_read`

Refactor `code_read::read()` tối thiểu để nhận cache dependency/context:

```text
ReadCodeRequest
  -> normalize + policy validation
  -> cache lookup
  -> miss: FileService full read + cache insert
  -> hit/miss entry: shared excerpt/checksum response builder
```

Không nhân bản các behavior Phase 1:

- path policy;
- exclusion policy;
- UTF-8 validation;
- line range semantics;
- output limit;
- AppError mapping;
- project scope.

Nên tách helper tạo response từ `CodeCacheEntry` để hit và miss dùng cùng một slicing implementation. Không tạo hai logic line-range khác nhau.

## 7. AppState/server wiring

Các vị trí cần khảo sát và thay đổi theo source hiện hành:

```text
src/app_state.rs
src/bootstrap/startup.rs
src/server/* hoặc binary server entry hiện hành
src/modules/tools/code_read.rs
src/modules/tools/mod.rs
```

Cần xác định chính xác server lifecycle trước khi edit; không giả định mọi CLI/MCP process đã nằm trong cùng AppState.

Wiring yêu cầu:

```text
server startup
  -> CodeCache::new(config)
  -> Arc<CodeCache>
  -> AppState/shared context
  -> code_read domain caller
```

Shutdown không cần persistence; cache memory được drop theo process. Không thêm file/database cache.

## 8. Tests bắt buộc

### 8.1. Unit CodeCache

- Insert entry và lookup trả full content.
- Key project/path phân biệt hai project cùng path.
- Full content không bị thay bằng excerpt.
- Byte accounting đúng sau insert/evict.
- LRU order cập nhật sau access.
- Insert vượt capacity evict đủ entry cũ.
- File vượt single-file limit bị reject.
- Entry đang snapshot dùng được sau eviction.
- Concurrent same-key miss không làm duplicate accounting hoặc partial entry.

### 8.2. Domain/FileService integration

Dùng fixture project và production FileService:

```text
read miss -> FileService read -> cache entry full content -> response excerpt
read hit -> không cần disk read lần thứ hai trong test seam -> response giống miss
```

Nếu cần đếm read, thêm test seam ở FileService boundary, không gọi trực tiếp filesystem. Test phải chứng minh:

- miss đọc đúng project;
- hit trả cùng excerpt/checksum;
- full content còn lại khi request range khác sau đó;
- project B không hit entry của project A;
- file vượt limit không được trả ngoài cache.

### 8.3. Regression Phase 1

Chạy lại tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Các failure đã biết của `mcp_http_isolation` và `skills_api` không được gán cho Phase 2 nếu Phase 2 không chạm các module đó; ghi riêng nếu full suite được chạy.

## 9. Observability và security

Được phép thêm metrics bounded:

```text
cache_hits
cache_misses
cache_evictions
cache_bytes_used
cache_capacity_rejections
```

Không ghi:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
full absolute project root
```

Path metric phải bounded/redacted nếu có khả năng chứa sensitive filename. Log eviction chỉ nên gồm reason, byte count và project-scoped identifier được phép.

## 10. Definition of Done

Phase 2 Revision 1 chỉ PASS khi:

```text
1. Một CodeCache instance được owner bởi shared forgerust-server AppState.
2. Cache key luôn gồm project_id + normalized relative path.
3. Cache miss đọc full file qua FileService trước khi trả excerpt.
4. Cache hit trả excerpt từ full cached content.
5. Hai request range khác nhau cùng file chứng minh full content được giữ.
6. Global hard capacity là 500 MB với byte accounting rõ ràng.
7. LRU eviction giữ bytes_used <= 500 MB.
8. Single-file limit ngăn một file chiếm toàn bộ cache.
9. Concurrent miss không tạo partial entry, duplicate accounting hoặc cross-project leak.
10. FileService/path policy/AppError/Phase 1 line and checksum semantics không bị bypass.
11. Targeted CodeCache tests và Phase 1 regression tests có evidence.
12. Không claim TTL, fingerprint freshness, watcher update, MCP registration,
    daemon bridge hoặc production SLO từ Phase 2.
```

## 11. Handoff sang Phase 3/4

Sau Phase 2, artifact cần bàn giao:

```text
CodeCache API + ownership trong server state
CodeCacheKey project-safe
full-file CodeCacheEntry
capacity/accounting/LRU behavior
code_read hit/miss integration
concurrency behavior
metrics không chứa source
```

Phase 3 sẽ bổ sung TTL và fingerprint freshness; Phase 4 sẽ nối `SourceWatcher` để update-if-cached/evict. Không thiết kế workaround trong Phase 2 để giả lập các behavior đó.

## 12. Evidence limitations

```text
Phase 1 targeted acceptance: PASS theo report.
Full all-targets: FAIL/PARTIAL do known unrelated failures.
Phase 2 plan: approved to start after owner acceptance.
Phase 2 runtime: chưa triển khai trong tài liệu này.
Remote CI exact SHA: NOT VERIFIED.
Production SLO: NOT CLAIMED.
```
