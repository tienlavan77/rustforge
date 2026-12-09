# Hướng dẫn sửa `code_read` checksum — Revision 1

> Ngày: 2026-12-08
> Tài liệu đầu vào: `docs/code-read/repair/report.md`, `docs/code-read/repair/fix-checksum.md`
> Trạng thái: IMPLEMENTATION GUIDANCE — report ghi production checksum path đã triển khai; worker refresh end-to-end vẫn chưa được xác minh trong report.

## 1. Mục tiêu

Giữ `code_read` trên strict indexed-read path:

```text
trusted Session.project_id
  -> normalize exact relative path
  -> lấy indexed checksum từ code_index_files
  -> đọc source hiện tại qua FileService
  -> lấy current checksum
  -> so sánh indexed checksum và current checksum
  -> khớp: trả content + checksum
  -> lệch: stale_index, không trả content thành công
```

Không sửa theo hướng tin `project_id` hoặc checksum do caller tự gửi. `expected_sha256` chỉ là evidence handoff từ `code_search`.

## 2. Những gì report đã xác nhận

Theo `docs/code-read/repair/report.md`:

```text
FileService::indexed_checksum(project_id, path): đã có
read_indexed_with_cache(): đã có cho MCP/daemon
IndexFileNotFound và StaleIndex: đã có
MCP/daemon mapping index_not_found và stale_index: đã có
project isolation/root confinement/cache freshness: PASS
```

Regression hiện có:

```text
code_read: 10 passed, 0 failed, 0 ignored
mcp_stdio: 4 passed, 0 failed, 0 ignored
code_read_daemon_process: 1 passed, 0 failed, 0 ignored
cargo fmt --check: PASS
cargo check --all-targets: PASS
```

Không được viết lại các guard đã pass chỉ để xử lý một kết quả stale.

## 3. Flow cần giữ trong production

### 3.1. Scope và path

```text
Session.project_id
  -> ReadCodeRequest.project_id
  -> query code_index_files bind project_id
  -> FileService đọc cùng project_id
  -> CodeCache key gồm project_id + normalized path
```

Bắt buộc:

- reject `arguments.project_id` theo MCP contract;
- reject unbound session bằng `project_context_required`;
- normalize relative path trước query và trước FileService;
- không dùng path search mơ hồ;
- không đọc trực tiếp filesystem ngoài FileService.

### 3.2. Indexed checksum

Query checksum phải dùng exact key:

```sql
SELECT sha256
FROM code_index_files
WHERE project_id = ? AND path = ?
```

Nếu không có row:

```text
CodeReadError::IndexFileNotFound
-> MCP/daemon: index_not_found
```

Không fallback sang checksum caller hoặc trả source như current khi index row không tồn tại.

### 3.3. Current source và cache

`read_indexed_with_cache()` phải đảm bảo content và checksum cùng một revision:

```text
cache hit
  -> kiểm tra TTL/fingerprint
  -> còn fresh: dùng content + checksum của entry

cache miss/stale
  -> FileService đọc bounded source
  -> lấy current checksum
  -> cập nhật cache hoàn chỉnh
```

Không giữ mutex cache qua async FileService read. Không cho cache entry cũ vượt qua fingerprint/TTL để biến index stale thành current.

### 3.4. So sánh checksum

```text
indexed_sha256 == current_sha256
  -> trả content, current checksum, stale=false

indexed_sha256 != current_sha256
  -> CodeReadError::StaleIndex
  -> MCP/daemon: stale_index
  -> không đặt source content vào error response
```

Nếu response expose hai checksum, chỉ trả bounded metadata:

```text
indexed_sha256
current_sha256
stale_against_index: true
```

Không trả absolute root, SQL error, credential hoặc source content trong lỗi.

## 4. `expected_sha256` từ `code_search`

Giữ hai kiểm tra riêng:

```text
indexed_sha256 vs current_sha256
  = quyết định source có current theo Code Index hay không

expected_sha256 vs current_sha256
  = kiểm tra evidence handoff từ caller/search
```

`expected_sha256` không được dùng để:

```text
- cấp quyền project;
- thay thế indexed checksum;
- bỏ qua stale index;
- ép code_read trả source.
```

Nếu search metadata cũ, agent phải:

```text
1. gọi lại code_search;
2. chờ worker/index commit nếu file vừa thay đổi;
3. gọi lại code_read bằng metadata mới.
```

## 5. Worker/index cần xác minh bổ sung

Report ghi rõ:

```text
worker refresh after source change: NOT VERIFIED
```

Vì vậy không được claim toàn bộ flow đã hoàn tất chỉ từ `code_read` tests. Cần bổ sung acceptance qua production path:

```text
FileService ghi source H2
  -> enqueue watcher/index job
  -> worker claim job đúng project
  -> worker đọc FileService và tính H2
  -> index_repository ghi code_index_files.sha256 = H2
  -> code_search trả H2
  -> code_read kiểm tra H2 == current H2
```

Acceptance phải kiểm tra riêng:

- worker process/status;
- job `completed`, không phải `failed`/`skipped`;
- index row checksum đúng path/project;
- receipt hoặc index version sau commit;
- code_search trả checksum mới;
- code_read không còn `stale_index` sau re-index.

`worker active` hoặc PID còn tồn tại không đủ làm bằng chứng worker đã cập nhật file cụ thể.

## 6. Regression tests cần giữ và mở rộng

### 6.1. Indexed match

```text
index H1
read current H1
-> success, content có mặt, stale=false
```

### 6.2. Stale index

```text
index H1
source đổi H2, chưa re-index
-> stale_index
-> không có content trong error response
```

### 6.3. Missing index row

```text
source có nhưng code_index_files không có row
-> index_not_found
```

### 6.4. Worker refresh

```text
index H1
source đổi H2
enqueue/process production worker
-> code_index_files = H2
-> code_search = H2
-> code_read = success với H2
```

### 6.5. Cache freshness

```text
read H1 để warm cache
source đổi H2
read lại
-> không trả H1 như current
-> cache reload hoặc stale đúng contract
```

### 6.6. Scope isolation

```text
P1/P2 cùng relative path
-> indexed checksum/content không lẫn nhau
```

### 6.7. MCP/daemon guards

```text
arguments.project_id có mặt -> project_context_mismatch
unbound session -> project_context_required
caller checksum sai -> stale/evidence mismatch đúng contract
```

## 7. Không sửa theo các hướng sau

```text
- Không bỏ indexed checksum lookup.
- Không fallback sang checksum từ caller khi index row thiếu.
- Không trả content như current khi indexed/current checksum lệch.
- Không bỏ stale_index để làm handoff xanh.
- Không cho caller gửi project_id để bind scope.
- Không bỏ project_id khỏi CodeCacheKey.
- Không bypass FileService.
- Không để code_search đọc staged/edit overlay.
- Không claim worker refresh từ process active בלבד.
```

## 8. Validation sau khi chỉnh sửa

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thêm worker integration test, phải chạy test đó qua production queue/worker/index path và báo riêng:

```text
passed / failed / ignored
worker job status
index checksum
search checksum
read checksum
```

## 9. Definition of Done

```text
1. code_read query indexed checksum theo project + exact relative path.
2. current source chỉ đọc qua FileService/validated CodeCache.
3. indexed checksum và current checksum cùng revision được so sánh.
4. match trả content + checksum.
5. mismatch trả stale_index bounded và không trả content thành công.
6. missing index row trả index_not_found.
7. expected_sha256 chỉ là handoff evidence.
8. worker refresh end-to-end được chứng minh bằng job/index/search/read evidence.
9. cache không trả stale content như current.
10. MCP/daemon project isolation và context guards vẫn PASS.
11. Không claim remote CI, production rollout hoặc SLO từ local evidence.
```
