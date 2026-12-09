# Code Read Phase 2 — Revision 2

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-2/revision-1.md`  
> Trạng thái: **IMPLEMENTATION REVIEW — TARGETED CACHE EVIDENCE ĐÃ PASS, CẦN CHỐT INTEGRATION VÀ SEMANTICS**

## 1. Kết luận từ report

Phase 2 Revision 1 đã triển khai:

```text
CodeCacheKey(project_id, normalized_relative_path)
CodeCacheEntry(full_content, checksum, line metadata, accounting)
CodeCache(capacity, single-file limit, mutex-protected LRU state)
read_with_cache(FileService miss -> full insert -> excerpt; hit -> cached full content)
AppState owns one Arc<CodeCache> per server process
```

Targeted evidence hiện có:

```text
code_read integration: 6 passed
LRU eviction: covered
oversized rejection: covered
project isolation: covered
full-file retention across multiple ranges: covered
MariaDB/FileService integration: covered
```

Trạng thái đúng:

```text
Phase 2 basic cache: PASS theo targeted local evidence
Full repository: FAIL/PARTIAL do mcp_http_isolation và skills_api
TTL/fingerprint/watcher/MCP/HTTP/daemon: NOT OPENED
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Revision 2 không mở Phase 3/4/5/6. Chỉ yêu cầu sửa hoặc bổ sung nếu review tìm thấy gap thật trong Phase 2 cache foundation.

## 2. Các điểm cần xác minh trước khi đóng Revision 2

### 2.1. Xác minh mọi server-aware caller dùng cùng `Arc<CodeCache>`

Report nói `AppState` sở hữu một cache mỗi server process, nhưng cần chứng minh bằng code path, không chỉ bằng struct tồn tại.

Kiểm tra:

```text
server startup
  -> tạo CodeCache đúng một lần
  -> đặt vào AppState/shared context
  -> request code_read lấy cùng Arc
  -> read_with_cache dùng cache đó
```

Phải loại trừ các lỗi:

- tạo `CodeCache::new()` trong mỗi request;
- tạo cache riêng trong `read_with_cache`;
- CLI/MCP adapter tạo cache local khác với AppState;
- một caller vẫn gọi `read()` bypass cache khi đã được tuyên bố là server-aware;
- clone state nhưng vô tình clone cache state thay vì clone `Arc`.

Nếu `read()` compatibility vẫn tồn tại, ghi rõ caller nào được phép dùng uncached path và không claim toàn bộ code_read đã cache. Nếu mục tiêu Phase 2 là server path cache bắt buộc, sửa caller production tương ứng và thêm test để chứng minh.

### 2.2. Chuẩn hóa đơn vị capacity 500 MB

Report dùng `500 MiB`, trong khi plan yêu cầu `500 MB`. Coder phải chốt một đơn vị duy nhất:

```text
500 MB decimal  = 500_000_000 bytes
hoặc
500 MiB binary  = 524_288_000 bytes
```

Khuyến nghị dùng tên config/constant thể hiện rõ đơn vị (`MAX_CACHE_BYTES`) và ghi exact byte value trong report/config docs. Không dùng chữ “500 MB” nếu implementation thực tế là MiB mà không giải thích.

Acceptance cần assert:

```text
bytes_used <= configured MAX_CACHE_BYTES
```

Không chỉ assert số entry hoặc content bytes.

### 2.3. Rà soát byte accounting

Accounting phải bao gồm đúng các allocation cache-owned mà implementation tuyên bố:

```text
full_content
line offsets/metadata
normalized key/path storage
entry metadata
```

Kiểm tra các case:

- insert một entry;
- hit nhiều lần;
- evict một entry;
- replace cùng key;
- reject oversized entry;
- insert nhiều project/path;
- panic/error giữa reserve và insert.

Sau mọi operation phải giữ invariant:

```text
0 <= bytes_used <= MAX_CACHE_BYTES
bytes_used == sum(accounted live entries)
```

Không để duplicate accounting khi cùng key được load đồng thời hoặc replace entry cũ. Không trừ nhầm bytes của entry mới khi eviction entry cũ.

### 2.4. Bảo đảm full-file retention, không cache excerpt

Giữ test hiện có và bổ sung assertion rõ ràng nếu cần:

```text
1. Request range A trên file.
2. Request range B khác trên cùng file.
3. Request B phải lấy được source từ full cached content.
4. Không được chứng minh chỉ bằng việc hai excerpt giống nhau.
```

Cache entry phải giữ full bytes của file sau miss. `line_offsets` chỉ là index; không được dùng làm thay thế content. Không cho response đầu tiên trả trước khi full entry insert hoàn tất.

### 2.5. Kiểm tra capacity rejection không bypass cache

Khi file quá lớn hoặc cache không thể reserve:

```text
-> trả shared bounded error
-> không trả source trực tiếp từ FileService
-> không insert partial entry
-> accounting không thay đổi sai
```

Thêm/assert test rằng sau capacity rejection:

- không có entry partial;
- bytes_used không vượt hard limit;
- request sau không nhận content từ bypass path;
- error không chứa raw source, absolute root hoặc secret.

### 2.6. Kiểm tra concurrency và lock boundary

Phase 2 report nói mutex-protected LRU. Review phải xác minh:

- không giữ mutex qua `.await` của FileService;
- snapshot `Arc` được lấy trước khi unlock để eviction không làm dangling reference;
- hai miss cùng key không làm duplicate accounting hoặc partial insert;
- hai key khác nhau không bị deadlock;
- replace/eviction atomic đối với request đọc đồng thời;
- LRU sequence không overflow làm sai ordering.

Nếu implementation chưa có singleflight, double-check sau FileService read phải đủ để không ghi đè entry mới bằng load cũ. Nếu chưa đủ, ghi gap và bổ sung per-key generation/guard tối thiểu trong Phase 2; không đẩy một correctness bug sang Phase 3.

### 2.7. Giữ nguyên Phase 1 security boundary

Cache không được bypass các guard Phase 1:

```text
normalize path
FileService project root/path policy
exclusion policy
UTF-8 validation
project_id binding
actual checksum/stale semantics
line and response bounds
```

Cache key không phải authorization. Request từ project A không được hit entry project B dù path giống nhau. Không nhận `project_id` từ agent để override trusted session/context.

## 3. Tests cần bổ sung nếu review chưa đủ

Chỉ thêm test cho gap thực tế; không tạo test trùng lặp để tăng số PASS.

### 3.1. Unit cache

```text
- replace cùng key cập nhật accounting chính xác;
- rejected insert giữ nguyên state;
- eviction nhiều entry để đủ capacity;
- snapshot vẫn đọc được sau eviction;
- concurrent same-key load không duplicate state;
- empty file vẫn là full cached entry hợp lệ.
```

### 3.2. Integration FileService/domain

```text
- miss đọc đúng project và insert trước response;
- hit range thứ hai dùng full content;
- cùng relative path giữa hai project không leak;
- expected checksum/stale semantics vẫn đúng trên hit và miss;
- exclusion/path/read-limit vẫn bị chặn trước cache access hoặc trước source return.
```

Nếu cần instrument số lần đọc, dùng test seam ở FileService boundary; không dùng direct filesystem hoặc mock làm mất project policy.

### 3.3. AppState wiring

Thêm test/instrumentation chứng minh hai request qua cùng server state dùng cùng cache instance. Không cần test daemon bridge ở Phase 2; cross-process sharing là Phase 6.

## 4. Những việc không được làm trong Revision 2

```text
Không thêm TTL hoặc sweeper.
Không thêm fingerprint/stat freshness.
Không nối SourceWatcher update/eviction.
Không đăng ký MCP capability/schema/dispatch.
Không mở HTTP route.
Không dựng Unix-socket/HTTP daemon bridge.
Không sửa mcp_http_isolation hoặc skills_api chỉ để full suite xanh.
Không claim cache freshness sau external edit.
Không claim production SLO từ targeted local tests.
```

Một cache hit hiện tại chỉ chứng minh lookup trong memory process; chưa chứng minh file trên disk chưa đổi. Điều này phải được ghi rõ trong code comments/report nếu cần.

## 5. Validation sau chỉnh sửa

Nếu không có production change, không cần chạy lại toàn bộ validation đã có. Nếu có chỉnh code/test, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạy full suite, giữ cách ghi evidence:

```text
passed
failed
ignored
known unrelated failures
```

Full all-targets chỉ được gọi PASS khi command hoàn tất exit 0 và không có ignored capability bị che giấu. Hiện report vẫn phải giữ `FAIL/PARTIAL` vì `mcp_http_isolation` và `skills_api`.

## 6. Cập nhật report

Sau review, cập nhật `docs/code-read/report.md`:

### Nếu không phát hiện gap

Ghi:

```text
Phase 2 Revision 2 review: PASS (targeted local evidence)
CodeCache basic hit/miss/accounting/LRU/project isolation: PASS
TTL/fingerprint/watcher/MCP/HTTP/daemon: NOT OPENED
Full repository: FAIL/PARTIAL due known unrelated failures
```

### Nếu phát hiện và sửa gap

Ghi exact:

```text
finding
minimal fix
files changed
new/updated tests
commands and results
```

Không đổi lịch sử Revision 1; thêm section Revision 2 review.

## 7. Definition of Done

Revision 2 được xem là hoàn tất khi:

```text
1. Một Arc<CodeCache> được tạo/owned bởi shared AppState, không tạo per request.
2. Server-aware code_read callers thực sự dùng cache đó hoặc được ghi rõ là uncached.
3. Key luôn gồm project_id + normalized relative path.
4. Miss đọc full file qua FileService và insert trước response.
5. Hit slice từ full content; range thứ hai không cần source partial cache.
6. Capacity unit và exact byte limit được ghi rõ.
7. Accounting không âm, không duplicate và không vượt hard cap.
8. LRU eviction và oversized/capacity rejection không bypass cache.
9. Concurrency không tạo partial entry, stale overwrite trong Phase 2 flow hoặc use-after-evict.
10. Phase 1 path/security/checksum semantics không bị bypass.
11. Targeted evidence được cập nhật trung thực.
12. Không claim TTL, fingerprint, watcher freshness, MCP/daemon sharing hoặc production SLO.
```
