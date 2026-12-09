# Kế hoạch sửa `code_read` — xác minh checksum với Code Index

> Ngày: 2026-12-08
> Trạng thái: PLAN ONLY — chưa sửa production code
> Phạm vi: `code_read` hiện tại; không triển khai EditCache/staged write

## 1. Mục tiêu

Đảm bảo `code_read` chỉ trả source như một kết quả **current và hợp lệ** khi checksum của file hiện tại khớp checksum revision đã được worker ghi vào Code Index database.

Luồng mục tiêu:

```text
code_read(project_id từ trusted Session, path)
  -> lấy indexed checksum từ code_index_files
  -> đọc code hiện tại qua FileService
  -> lấy/tính current checksum
  -> so sánh indexed_checksum với current_checksum
  -> giống nhau: trả content + checksum
  -> khác nhau: không trả content, trả stale_index
```

`project_id` không lấy từ tool arguments. `CodeCache` chỉ tối ưu đọc và không được làm thay đổi freshness semantics.

## 2. Contract kết quả

### 2.1. Checksum khớp

Khi:

```text
indexed_sha256 == current_sha256
```

`code_read` trả response bounded hiện tại, gồm tối thiểu:

```json
{
  "project_id": 10,
  "path": "src/file.rs",
  "sha256": "sha256:H1",
  "content": "...",
  "stale_against_index": false,
  "truncated": false
}
```

Line range, `total_lines`, `start_line`, `end_line` vẫn tuân theo bound hiện tại.

### 2.2. Checksum không khớp

Khi:

```text
indexed_sha256 != current_sha256
```

Không trả `content` như kết quả thành công/current. Trả lỗi bounded:

```json
{
  "error": "stale_index",
  "project_id": 10,
  "path": "src/file.rs",
  "indexed_sha256": "sha256:H1",
  "current_sha256": "sha256:H2",
  "stale_against_index": true
}
```

Không đưa source content, absolute root, credential hoặc dữ liệu nội bộ vào lỗi.

Sau đó agent phải chạy lại:

```text
code_search
  -> lấy metadata revision mới
code_read
  -> xác minh lại H2 == current checksum
```

## 3. Boundary và nguồn dữ liệu

### 3.1. Trusted scope

```text
MCP Session.project_id
  -> ReadCodeRequest.project_id
  -> mọi query code_index_files có project_id
  -> FileService đọc cùng project_id
```

Không chấp nhận `arguments.project_id` làm authorization. Guard project-context hiện tại phải giữ nguyên.

### 3.2. Indexed checksum

Thêm một repository/domain query bounded lấy checksum theo:

```text
(project_id, normalized_relative_path)
```

Nguồn là `code_index_files.sha256`. Query phải bind `project_id` và exact path; không dùng path search mơ hồ hoặc row thuộc project khác.

Cần quyết định rõ trường hợp không có row:

```text
index row không tồn tại -> stale_index hoặc index_not_found
```

Không được coi `code_read` độc lập là current nếu contract yêu cầu xác minh Code Index.

### 3.3. Current checksum

Đọc nội dung qua `FileService` và lấy checksum từ bytes hiện tại. Không dùng direct filesystem access. Nếu `CodeCache` có entry, phải kiểm tra fingerprint/TTL trước khi dùng; cache entry hết hạn hoặc fingerprint đổi phải reload qua FileService.

## 4. Thay đổi production dự kiến

### Bước 1 — Mở rộng request/response nội bộ

Giữ `ReadCodeRequest` và trusted project scope. Có thể thêm field nội bộ để biểu thị checksum index đã xác minh, nhưng không cho caller điều khiển project scope.

Response cần phân biệt:

```text
sha256 = current checksum khi success
indexed_sha256 = checksum index dùng để verification nếu cần expose
stale_against_index = true/false
```

Không phá bounded response hiện tại.

### Bước 2 — Thêm query repository checksum

Tạo helper trong code-index repository hoặc lớp domain phù hợp:

```rust
fetch_file_checksum(project_id, normalized_path) -> Option<String>
```

Yêu cầu:

- query có `project_id`;
- exact normalized relative path;
- không trả row deleted/inactive nếu schema có lifecycle guard;
- map lỗi database thành domain error bounded;
- không đọc filesystem trực tiếp.

### Bước 3 — Xác minh trước khi trả response

Trong `read_with_cache`:

```text
normalize path
-> validate expected checksum nếu có
-> lấy indexed checksum từ database
-> lấy current content/checksum từ FileService/CodeCache freshness path
-> so sánh indexed/current
-> mismatch: stale_index, không content
-> match: tạo bounded line excerpt và trả response
```

Cần tránh cache race: checksum và content phải thuộc cùng một revision. Nếu fingerprint thay đổi trong lúc đọc, reload hoặc trả stale thay vì kết hợp checksum cũ với content mới.

### Bước 4 — Giữ kiểm tra `expected_sha256`

`expected_sha256` từ `code_search` vẫn có thể dùng như evidence handoff:

```text
expected_sha256 != current_sha256
  -> stale_against_expected
```

Nhưng authorization không lấy từ field này. Nguồn quyết định current chính là:

```text
indexed_sha256 == current_sha256
```

Nếu indexed checksum và expected checksum khác nhau, phải trả trạng thái stale rõ ràng; không che mismatch bằng cách tin caller.

### Bước 5 — Map lỗi MCP

Thêm mapping bounded:

```text
CodeReadError::StaleIndex -> (-32000, "stale_index")
CodeReadError::IndexFileNotFound -> (-32000, "index_not_found")
```

Không trả SQL error, absolute path hoặc source content trong protocol error.

## 5. CodeCache semantics

Không dùng CodeCache để biến indexed snapshot thành current.

Cache entry phải giữ hoặc có thể lấy:

```text
project_id
normalized_relative_path
full content
current checksum
source fingerprint
TTL/expiry
```

Cache hit chỉ hợp lệ khi fingerprint/TTL còn hợp lệ. Khi cache entry stale:

```text
reload FileService
recalculate current checksum
compare with indexed checksum
```

Cache key vẫn là:

```text
(project_id, normalized_relative_path)
```

Không trộn `EditCache`; staged edit là hướng tương lai riêng trong `docs/edit-section-cache/mota.md`.

## 6. Worker/index acceptance

Worker phải được kiểm tra theo đúng pipeline:

```text
FileService đọc source
  -> tính checksum
  -> index_worker parse/index
  -> index_repository ghi code_index_files.sha256
  -> code_search trả snapshot checksum
```

Cần kiểm tra riêng:

```text
worker active != worker đã index thành công file cụ thể
```

Test/diagnostic cần phân biệt:

- worker đang active;
- job completed;
- job skipped vì source revision mới hơn;
- job failed;
- index row checksum;
- current FileService checksum;
- publication/index version.

Không claim worker hoạt động chỉ dựa trên PID/active status.

## 7. Regression tests bắt buộc

### 7.1. Match trả code

```text
1. Tạo disposable project và file fixture qua FileService.
2. Index fixture qua production worker/index path.
3. Tạo trusted MCP session.
4. Gọi code_read bằng project/path hợp lệ.
5. Assert indexed_sha256 == current_sha256.
6. Assert response có content và stale_against_index == false.
```

### 7.2. Mismatch không trả code

```text
1. Index fixture với checksum H1.
2. Thay đổi file qua FileService thành H2.
3. Chưa re-index.
4. Gọi code_read.
5. Assert lỗi stale_index.
6. Assert response lỗi không có content.
7. Assert indexed_sha256 == H1 và current_sha256 == H2 nếu contract expose hai giá trị.
```

### 7.3. Worker refresh sau thay đổi

```text
1. Index H1.
2. Sửa file thành H2 qua FileService.
3. Enqueue watcher/index job theo production path.
4. Chờ worker hoàn tất bounded.
5. Assert code_index_files.sha256 == H2.
6. Gọi code_search rồi code_read.
7. Assert code_read trả content với H2.
```

### 7.4. Cache freshness

```text
1. Đọc H1 để warm CodeCache.
2. Sửa file thành H2.
3. Đọc lại trước/sau fingerprint TTL boundary.
4. Assert không trả H1 như current.
5. Assert so sánh với indexed checksum dùng revision đúng.
```

### 7.5. Project isolation

```text
P1/P2 cùng relative path nhưng nội dung/checksum khác.
P1 không được đọc indexed checksum hoặc content của P2.
```

### 7.6. MCP contract

```text
arguments.project_id có mặt -> project_context_mismatch
unbound session -> project_context_required
same-session search -> read dùng trusted project
```

## 8. Validation commands

Sau implementation:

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

Nếu thêm repository/worker integration test, chạy thêm suite worker/search tương ứng và báo riêng ignored/failed/unrelated failures.

## 9. Không làm trong kế hoạch này

```text
- Không triển khai EditCache.
- Không triển khai workspace staged write.
- Không cho code_search đọc overlay chưa commit.
- Không bỏ FileService boundary.
- Không bỏ project_id khỏi CodeCacheKey.
- Không tin caller project_id làm authorization.
- Không trả content current kèm checksum index cũ mà không đánh dấu stale.
- Không claim worker healthy chỉ vì process active.
```

## 10. Definition of Done

```text
1. code_read lấy indexed checksum theo (project_id, normalized path).
2. code_read đọc current content qua FileService/CodeCache freshness path.
3. current checksum được tính/lấy từ content hiện tại.
4. indexed checksum và current checksum được so sánh.
5. Khớp: trả content + checksum current.
6. Không khớp: không trả content thành công; trả stale_index bounded.
7. expected_sha256 vẫn là evidence handoff, không phải authorization.
8. Worker refresh cập nhật index checksum sau commit/source change.
9. Cache không trả stale content như current.
10. Project isolation và MCP context guards vẫn PASS.
11. Không claim remote CI, production rollout hoặc SLO từ local evidence.
```
