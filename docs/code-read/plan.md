# Code Read qua FileService + Shared CodeCache — Implementation Plan

> Ngày: 2026-12-07  
> Trạng thái: **PLAN ONLY — chưa triển khai code**  
> Phạm vi: `code_read` cho agent CLI qua `forgerust-server`, dùng chung cho nhiều project do ForgeRust quản lý.

## 1. Mục tiêu sản phẩm

Xây dựng tool `code_read` để agent đọc code theo `path` và khoảng dòng từ kết quả `code_search`, với các yêu cầu bắt buộc:

```text
1. Mọi lần đọc file phải đi qua FileService.
2. Toàn bộ nội dung file được đọc phải nằm trong shared CodeCache trước khi trả response.
3. Cache dùng chung cho nhiều project trong một process forgerust-server.
4. Dung lượng cache tổng tối đa 500 MB.
5. SourceWatcher cập nhật nội dung cache khi file đang cache bị sửa.
6. File hết TTL nếu không có agent đọc hoặc watcher cập nhật thì bị clear khỏi cache.
7. Cache key luôn bind project_id + normalized relative path.
8. Agent không được truyền hoặc override project_id.
9. Cache không được trả nội dung cũ khi file đã đổi.
10. Không trả raw source từ code_search; raw code chỉ xuất hiện khi agent gọi code_read.
```

## 2. Kiến trúc được chọn: Phương án A

```text
Claude Code / Codex / agent CLI
          |
          | MCP stdio hoặc MCP client bridge
          v
forgerust-server (một process daemon)
  ├── AppState
  ├── một MySqlPool
  ├── một FileService
  ├── một CodeCache 500 MB dùng chung mọi project
  └── SourceWatcher / worker cập nhật cache
          |
          +── project A
          +── project B
          +── project N
```

`CodeCache` đặt trong `AppState`/shared server state của `forgerust-server`, không đặt riêng trong mỗi handler request. Các project dùng chung một cache instance nhưng không dùng chung key hoặc quyền truy cập.

### 2.1. Vì sao không dùng cache riêng trong `mcp-server` per project

Mỗi `forgerust mcp-server --project-id <id>` là một process riêng. Cache trong process đó không thể được SourceWatcher ở process khác cập nhật. Phương án A yêu cầu agent CLI kết nối qua daemon/server bridge để mọi reader và watcher cùng chạm một `CodeCache`.

Nếu daemon chưa chạy, phải có fallback rõ ràng:

```text
code_read request -> trả lỗi server_unavailable
hoặc explicit standalone mode có cache riêng, nhưng không claim shared-cache semantics
```

Không âm thầm nói rằng standalone MCP đang dùng cache chung khi thực tế không phải vậy.

## 3. Luồng `code_read`

### 3.1. Request contract

Tạo shared domain request, không đặt logic riêng trong MCP/HTTP/CLI adapter:

```rust
pub struct ReadCodeRequest {
    pub project_id: u64,             // server/session-bound, không nhận từ agent
    pub path: String,                // relative project path
    pub start_line: Option<u32>,     // 1-based, inclusive; default 1
    pub end_line: Option<u32>,       // 1-based, inclusive
    pub expected_sha256: Option<String>,
}
```

Giới hạn đề xuất:

```text
path: <= 512 chars
start_line >= 1
end_line >= start_line
max window: 300 lines mỗi request
max response bytes: 64 KiB
max full cached file: cấu hình rõ, ví dụ 8 MiB
```

`expected_sha256` lấy từ `code_search`; nếu khác checksum thực tế, response phải ghi `stale_against_expected=true` hoặc reject theo mode đã chốt. Không giả vờ rằng index và file disk là cùng revision.

### 3.2. Luồng MISS

```text
1. Validate project/session và normalize relative path.
2. Kiểm tra policy đọc file qua FileService boundary.
3. Tìm key (project_id, normalized_path) trong CodeCache.
4. Nếu MISS:
   a. gọi FileService::read_file_bounded(project_id, path, MAX_FULL_FILE_BYTES);
   b. validate UTF-8/source policy và giới hạn byte;
   c. tạo line offsets/index, checksum và fingerprint;
   d. insert toàn bộ nội dung file vào CodeCache;
   e. cắt start_line..=end_line từ entry vừa insert;
   f. trả ReadCodeResponse.
```

Không trả response trước khi cache insert thành công. Nếu cache đã đạt giới hạn và không evict được entry đủ hợp lệ, trả lỗi bounded `cache_capacity_exceeded`, không đọc file rồi trả bypass cache.

### 3.3. Luồng HIT

```text
1. Validate path/project qua FileService.
2. Lấy fingerprint hiện tại của file.
3. Nếu fingerprint khớp cache entry và TTL còn hạn:
   -> cập nhật last_access/TTL
   -> cắt dòng từ toàn bộ nội dung cache
   -> trả response.
4. Nếu fingerprint khác, TTL hết hạn hoặc entry corrupt:
   -> evict entry
   -> đọc lại qua FileService
   -> insert toàn bộ nội dung mới
   -> trả response mới.
```

Watcher là cơ chế cập nhật chủ động, nhưng correctness không được phụ thuộc hoàn toàn vào độ trễ event. Fingerprint check trước cache hit là chốt chống race khi agent sửa file ngay trước khi watcher xử lý event.

## 4. Thiết kế CodeCache 500 MB

### 4.1. Cache key và entry

```text
CacheKey:
  project_id: u64
  normalized_relative_path: String

CacheEntry:
  full_content: bytes hoặc Arc<[u8]>
  line_offsets: bounded vector/index
  sha256: String
  fingerprint: FileFingerprint
  loaded_at: Instant
  last_access_at: Instant
  expires_at: Instant
  content_bytes: usize
```

`FileFingerprint` tối thiểu:

```text
device/inode nếu platform hỗ trợ
size
mtime seconds + nanoseconds
```

Nếu filesystem không cung cấp đủ inode metadata, phải dùng fallback fingerprint an toàn hơn (stat size/mtime và checksum khi cần), không coi một fingerprint yếu là bằng chứng chắc chắn khi có race.

### 4.2. Dung lượng và eviction

```text
TOTAL_CACHE_BYTES = 500 * 1024 * 1024
MAX_ENTRIES: bounded, cấu hình rõ
MAX_SINGLE_FILE_BYTES: cấu hình rõ, nhỏ hơn tổng cache
```

- Eviction theo LRU/least-recently-used khi insert mới vượt 500 MB.
- TTL không thay thế LRU; entry có thể bị evict sớm vì thiếu dung lượng.
- Mọi accounting dùng byte thực tế của content + line index/metadata, không chỉ đếm số file.
- Per-project quota nên có để một project không chiếm toàn bộ 500 MB; đề xuất quota mềm theo tổng số project hoặc quota cứng configurable.
- Không log raw source khi eviction/metrics; chỉ log project ID đã được phép, path đã redacted/bounded, bytes và reason.

### 4.3. TTL và hoạt động

TTL phải là config, không hard-code trong nhiều module. Đề xuất:

```text
CODE_CACHE_TTL_SECS: mặc định 300 giây
CODE_CACHE_SWEEP_SECS: mặc định 30 giây
```

Mỗi lần agent đọc thành công cache entry:

```text
last_access_at = now
expires_at = now + TTL
```

Mỗi lần watcher cập nhật thành công entry:

```text
loaded_at = now
last_access_at = now
expires_at = now + TTL
```

Nếu không có agent đọc và watcher không cập nhật cho đến `expires_at`, background sweeper phải xoá entry. TTL sweep phải bounded theo batch để không block request.

## 5. SourceWatcher cập nhật cache

ForgeRust đã có watcher tại `src/worker/file_watcher.rs`; event `create/modify/remove` hiện đi qua `FileService` để lấy checksum/index job. Bổ sung cache hook tại cùng boundary:

### 5.1. Event modify/create

```text
1. nhận event và convert thành project-relative path.
2. kiểm tra exclude/path policy.
3. hỏi CodeCache xem key có đang tồn tại không.
4. nếu không tồn tại: không preload mặc định, tránh watcher đẩy toàn bộ repo vào 500 MB.
5. nếu tồn tại:
   a. đọc toàn bộ file mới qua FileService bounded;
   b. tạo entry mới hoàn chỉnh;
   c. atomic replace cache entry;
   d. refresh TTL.
6. nếu file vượt max size hoặc bị đọc lỗi: evict entry và ghi metric bounded.
```

Khuyến nghị mặc định là **update-if-cached**: watcher chỉ cập nhật file đã được agent đọc trước đó. Điều này giữ đúng yêu cầu “file trong cache phải luôn được cập nhật” mà không biến watcher thành preload toàn bộ repository.

### 5.2. Event remove/rename

- Xoá ngay cache key của path bị remove.
- Rename phải invalidate cả old path và new path; nếu new path đang cache thì đọc/replace theo fingerprint mới.
- Không để entry cũ tồn tại chỉ vì index job delete chưa hoàn tất.

### 5.3. Event ordering và atomicity

- Nhiều event liên tiếp phải được serialize theo `(project_id, path)` hoặc dùng generation/version để event cũ không ghi đè content mới.
- Watcher update phải replace entry atomically dưới lock/shard lock.
- Nếu watcher đọc giữa lúc file đang được ghi, retry bounded với backoff ngắn; nếu vẫn lỗi thì evict để lần `code_read` sau đọc lại.
- Watcher failure không được làm process server chết hoặc làm cache trả stale entry.

## 6. FileService boundary

Mọi disk read của `code_read` và watcher cache refresh phải đi qua `FileService`:

```text
FileService::read_file_bounded(project_id, path, max_bytes)
FileService path_policy::resolve
FileService exclude policy / .forgerust/excerpt
FileService checksum
```

Không cho `CodeCache` tự mở `std::fs::read` bằng path do agent truyền. Không cho MCP adapter làm filesystem scan. Cache chỉ nhận bytes sau khi FileService đã xác thực project scope/path policy.

Nên bổ sung API metadata nhỏ cho fingerprint (`stat_file`/`file_fingerprint`) trong FileService thay vì expose root path ra ngoài. API này cũng phải bind `project_id` và dùng cùng path policy.

## 7. `code_read` adapters

### 7.1. Shared domain

```text
CLI / MCP stdio / HTTP adapter
  -> ReadCodeRequest
  -> modules::tools::code_read::read()
  -> ReadCodeResponse
```

Không thêm SQL, ranking, cache riêng hoặc filesystem access trong adapter.

### 7.2. MCP stdio

Thêm handler compiled và schema bounded:

```text
ToolCapability::CodeRead
ToolHandler::CodeRead
code_read descriptor
run_tool -> shared code_read::read
```

`project_id` lấy từ session. Nếu arguments có `project_id`, trả `project_context_mismatch`. Nếu scope chỉ là stdio project-bound, không expose `code_read` qua HTTP.

### 7.3. Agent flow

```text
1. code_search(query có ngữ cảnh)
2. lấy path + start_line + end_line + sha256
3. code_read(path, start_line, end_line, expected_sha256)
4. agent sửa file
5. watcher update entry đang cache
6. code_read lần sau trả full content mới từ cache
```

`code_read` trả `cache_hit`, checksum thực tế, line range và stale-against-index status để agent biết evidence có thay đổi.

## 8. Concurrency và memory safety

- Dùng `Arc` + sharded locks hoặc `DashMap`/equivalent đã có trong dependency; không thêm dependency nếu chưa cần.
- Không giữ lock cache trong lúc gọi FileService/disk IO. Dùng double-check:
  ```text
  lock lookup -> miss -> unlock -> FileService read -> lock insert -> verify generation -> replace
  ```
- Tránh duplicate load cùng một file khi nhiều agent request đồng thời: per-key singleflight hoặc bounded load guard.
- Không trả `&str` trỏ vào entry có thể bị evict; clone/Arc snapshot trước khi unlock.
- Sweeper không xóa entry đang được response sử dụng; dùng Arc lifetime hoặc read guard an toàn.
- Metrics bounded:
  ```text
  hits, misses, stale_reloads, watcher_updates, evictions_ttl,
  evictions_lru, bytes_used, capacity_rejections, read_errors
  ```
  Không ghi raw source hoặc secret vào metrics/log.

## 9. Tests bắt buộc

### 9.1. Cache cơ bản

- MISS đọc qua FileService, cache full content trước response.
- HIT trả đúng đoạn dòng từ full cached content.
- Hai project có path giống nhau không đọc nhầm content.
- File vượt max size/capacity không bypass cache.
- LRU eviction khi tổng bytes vượt 500 MB.

### 9.2. TTL

- Entry được refresh khi agent đọc.
- Entry được refresh khi watcher update.
- Entry không có read/update bị sweeper xoá sau TTL.
- Entry hết TTL trước request phải reload qua FileService, không trả stale.

### 9.3. Watcher

- Agent đọc file → entry xuất hiện → sửa file bằng `FileService::write_file` → cache content mới.
- Sửa file trực tiếp ngoài FileService → watcher update cache.
- Delete/rename → old entry bị evict.
- Hai modify events đảo thứ tự không để event cũ ghi đè event mới.
- File đang ghi dở/retry failure → không trả content cũ; entry bị evict hoặc reload.

### 9.4. Security/isolation

- `../`, absolute path, symlink escape, excluded path, `.env`, binary/non-UTF8 bị reject theo FileService policy.
- MCP `project_id` override bị reject.
- Project A/B không leak cache.
- Cache key không chỉ dùng path hoặc checksum.
- Không có raw source trong log/error/metrics.

### 9.5. MCP/agent integration

- `code_search` trả line range → `code_read` đọc đúng range.
- `code_read` trả `structuredContent` có checksum/cache status.
- Sau agent edit + watcher event, lần đọc tiếp theo trả checksum/content mới.
- Global session không thấy tool project-bound.
- HTTP visibility giữ đúng scope đã chốt.

## 10. Rollout và vận hành

1. Thêm config với default an toàn:
   ```text
   CODE_CACHE_MAX_BYTES=524288000
   CODE_CACHE_TTL_SECS=300
   CODE_CACHE_SWEEP_SECS=30
   CODE_CACHE_MAX_SINGLE_FILE_BYTES=<bounded value>
   ```
2. Khởi tạo một cache instance trong `forgerust-server` AppState.
3. Gắn watcher vào cache manager theo project context.
4. Thêm health/metrics không chứa source.
5. Khi project bị xoá/dừng hoặc quyền thay đổi, invalidate toàn bộ entries của project.
6. Rebuild/reinstall binary cho Claude Code/Codex sau khi triển khai:
   ```bash
   cargo build --release --bin forgerust --bin forgerust-server
   ./target/release/forgerust install-bin --force
   ```
7. Restart/reconnect MCP client sau khi daemon protocol hoặc tool catalog thay đổi.

## 11. Phân phase triển khai

Nên triển khai theo thứ tự dưới đây thay vì code toàn bộ một lần. Mỗi phase phải pass gate của chính phase đó trước khi mở phase tiếp theo. Phạm vi vẫn là implementation plan; chưa có phase nào được xem là đã triển khai hoặc đã pass.

### Phase 0 — Chốt architecture và transport

**Mục tiêu:** khóa các quyết định ảnh hưởng đến shared-cache semantics trước khi viết cache nghiệp vụ.

**Công việc:**

- Xác nhận `forgerust-server` là owner duy nhất của một `CodeCache` dùng chung.
- Xác định transport để MCP client kết nối daemon: MCP HTTP/Unix socket hoặc stdio bridge.
- Xác định `code_read` ban đầu là project-scoped; HTTP/Streamable HTTP chỉ mở bằng policy riêng.
- Chốt config và default:
  ```text
  CODE_CACHE_MAX_BYTES=524288000
  CODE_CACHE_TTL_SECS=300
  CODE_CACHE_SWEEP_SECS=30
  CODE_CACHE_MAX_SINGLE_FILE_BYTES=<bounded value>
  MAX_READ_LINES=300
  MAX_READ_RESPONSE_BYTES=65536
  ```
- Ghi rõ standalone `mcp-server --project-id` không được claim shared-cache semantics.

**Gate:** có request/response contract, transport contract, lifecycle owner và fallback/error behavior được ghi rõ.

### Phase 1 — Shared `code_read` domain và FileService boundary

**Mục tiêu:** hoàn thiện tool domain độc lập với cache và adapter.

**Công việc:**

- Tạo `ReadCodeRequest` và `ReadCodeResponse` trong shared domain.
- Thêm `modules::tools::code_read::read()`.
- Đọc file chỉ qua `FileService`, áp dụng path policy, project scope, exclude/sensitive policy và byte limit.
- Validate line range và cắt `start_line..=end_line`.
- Tính/trả SHA-256 và xử lý `expected_sha256`/`stale_against_expected`.
- Không thêm filesystem access hoặc logic riêng vào CLI/MCP/HTTP adapter.

**Gate:** test path security, line slicing, checksum mismatch, max limits và project isolation pass.

### Phase 2 — CodeCache cơ bản trong `forgerust-server`

**Mục tiêu:** thực hiện full-file cache miss/hit với giới hạn 500 MB.

**Công việc:**

- Tạo `CodeCache` trong shared `AppState` của `forgerust-server`.
- Dùng key `(project_id, normalized_relative_path)`.
- Cache miss đọc toàn bộ file qua `FileService`, insert full content trước khi trả excerpt.
- Cache hit slice từ full content đã lưu.
- Thêm byte accounting, max single-file size, hard capacity 500 MB và LRU eviction.
- Không bypass cache nếu insert không thành công.

**Gate:** test hit/miss, chứng minh full content được cache, cùng path giữa hai project, capacity và LRU pass.

### Phase 3 — TTL, fingerprint và stale protection

**Mục tiêu:** không trả content cũ khi file đổi hoặc entry hết hạn.

**Công việc:**

- Thêm TTL cho từng entry và background sweeper bounded.
- Refresh TTL sau agent read thành công.
- Thêm fingerprint/stat API qua `FileService`.
- Cache hit kiểm tra fingerprint trước khi trả content.
- Fingerprint khác hoặc TTL hết hạn phải reload toàn bộ file.
- Thêm per-key singleflight/load guard và generation nếu cần để tránh duplicate load/stale overwrite.

**Gate:** test TTL refresh/expiry, external edit trước watcher, concurrent miss và stale reload pass.

### Phase 4 — SourceWatcher cập nhật cache

**Mục tiêu:** cache entry đang tồn tại phản ánh file mới sau watcher event.

**Công việc:**

- Trong `SourceWatcher`, modify/create chỉ update-if-cached.
- Reread toàn bộ file qua `FileService`, atomic replace entry và refresh TTL.
- Delete evict ngay; rename invalidate old path và xử lý new path.
- Serialize theo key hoặc dùng generation để event cũ không ghi đè event mới.
- Retry bounded khi file đang được ghi; nếu thất bại thì evict, không giữ stale content.

**Gate:** agent read -> file edit -> watcher update -> code_read mới; delete/rename; out-of-order events và retry failure pass.

### Phase 5 — MCP `code_read` integration

**Mục tiêu:** expose tool qua MCP project-bound stdio mà vẫn dùng shared domain/cache.

**Công việc:**

- Thêm `ToolCapability::CodeRead`, `ToolHandler::CodeRead`, catalog và bounded input schema.
- Dispatch vào `code_read::read()` và serialize `structuredContent`.
- Lấy `project_id` từ session; reject caller truyền `project_id` bằng `project_context_mismatch`.
- Không thêm SQL, ranking, filesystem scan hoặc cache riêng trong MCP adapter.
- Giữ HTTP out-of-scope cho đến khi có gate/policy riêng.

**Gate:** `tools/list`, `tools/call`, structured response, override rejection, session/project isolation và policy visibility pass.

### Phase 6 — Daemon/bridge integration

**Mục tiêu:** chứng minh watcher và agent clients thật sự dùng cùng một cache instance.

**Công việc:**

- Gắn worker/watcher và MCP request vào cùng `forgerust-server` state.
- Hoàn thiện daemon lifecycle, startup/shutdown và server-unavailable error.
- Cập nhật Claude Code/Codex connection config để đi qua daemon/bridge.
- Test ít nhất hai client hoặc hai project cùng daemon.
- Không gọi standalone process-local cache là shared cache.

**Gate:** client A đọc file, watcher cập nhật, client B/project phù hợp quan sát đúng content mới; project khác không leak content.

### Phase 7 — Validation, benchmark và rollout

**Mục tiêu:** thu thập evidence bounded và triển khai có kiểm soát.

**Công việc:**

- Benchmark hit/miss, concurrent reads, watcher update, TTL sweep và memory gần giới hạn.
- Kiểm tra log/metric không chứa raw source, secret hoặc credential.
- Chạy `cargo fmt --check`, `cargo check --all-targets`, targeted tests và `git diff --check`.
- Ghi riêng passed/failed/ignored, local/remote và bounded/production evidence.
- Rebuild/install binary và reconnect MCP client sau thay đổi protocol/catalog.

**Gate:** Definition of Done bên dưới pass trong phạm vi đã chạy; không claim production SLO, remote CI hoặc full Phase 4 nếu chưa có evidence tương ứng.

### Thứ tự dependency

```text
Phase 0
  -> Phase 1
  -> Phase 2
  -> Phase 3
  -> Phase 4
  -> Phase 5
  -> Phase 6
  -> Phase 7
```

Không nên mở MCP integration trước khi shared domain và cache semantics ổn định. Đặc biệt không đánh dấu hoàn thành nếu MCP gọi được tool nhưng vẫn chạy trong process riêng không thể được watcher cập nhật.

## 12. Definition of Done

```text
1. CodeCache shared nằm trong một forgerust-server process và hỗ trợ nhiều project.
2. Tổng cache bị giới hạn cứng 500 MB, có byte accounting + LRU eviction.
3. Mọi cache entry có TTL; không read/update đến hạn thì bị sweeper clear.
4. code_read luôn đọc qua FileService và insert full file vào cache trước response.
5. Cache HIT luôn kiểm tra fingerprint; không trả stale content.
6. SourceWatcher update-if-cached file content sau modify/create và evict sau remove/rename.
7. Event ordering, concurrent load và eviction không gây stale overwrite/use-after-evict.
8. Project isolation, path policy, exclusion và secret boundaries được test.
9. MCP code_read dùng shared domain, session-bound project_id, không có SQL/filesystem riêng.
10. Agent flow code_search -> code_read -> edit -> watcher update -> code_read mới được test end-to-end.
11. Không claim cache shared khi đang chạy standalone per-process mcp-server; fallback semantics được ghi rõ.
12. Từng phase có gate và evidence riêng; phase sau không được dùng để che khuất gate chưa pass của phase trước.
```
