# Code Search — Last Phase Revision 10
## Hướng dẫn sửa code nhanh để hoàn tất benchmark evidence

> Ngày: 2026-12-07
>
> Đã đọc:
>
> - `docs/search-code/last-phase/report.md`
> - `docs/search-code/last-phase/benchmark-report.md`
> - `docs/search-code/last-phase/revision-9.md`
>
> Trạng thái: IMPLEMENTATION NOW — coder phải sửa code ngay, không tiếp tục điều tra/report-only.

## 1. Kết luận ngắn từ hai report

Evidence hiện tại đã đủ cho:

```text
MVP CLI/HTTP: PASS targeted
Benchmark bounded execution: PASS
Bounded concurrency runner: đã có trong code
Query-plan representative shapes: PASS bounded
```

Evidence còn thiếu thực tế:

```text
exact production fetch_related SQL parity: NOT VERIFIED
relation fixture/latency: NOT VERIFIED vì related=0
```

Không cần mở thêm investigation. Hãy sửa đúng hai điểm trên. Nếu không thể hoàn tất một điểm sau khi đã thử đường production path, giữ status `NOT VERIFIED`, ghi blocker cụ thể và chuyển sang điểm tiếp theo.

## 2. Thứ tự sửa code — làm theo đúng thứ tự này

### Bước 1 — Tạo relation fixture thật trước

Sửa `tests/search_benchmark.rs` trước khi đụng report.

Dùng đúng pattern đã pass trong `tests/search_code.rs`:

```rust
parse_scanned_file(...)
replace_file(scope, &pool, &scanned).await
reconcile_project(&pool, scope).await
search(... include_related: true ...)
```

Dùng fixture nhỏ, không phụ thuộc `file_count`:

```text
src/functions.rs: pub fn load() {}
src/service.rs: use crate::functions::load; pub fn run() { load(); }
```

Seed hai file cùng project, reconcile, sau đó chạy request relation cụ thể, ưu tiên:

```text
query = "run"
relation = "imports"
include_related = true
```

Nếu `imports` không được parser tạo ổn định, dùng `calls`, theo đúng relation đã chứng minh trong `search_code.rs`. Không tự insert vào:

```text
code_index_imports
code_index_dependencies
code_index_calls
code_index_references
code_index_tests
```

Bắt buộc fail-loud trước benchmark:

```rust
assert!(!response.results.is_empty());
assert!(response.results.iter().any(|result| !result.related.is_empty()));
```

In một dòng evidence an toàn:

```text
relation_fixture=production_path relation=<name> relation_rows=<n>
```

Nếu sau khi dùng parser/index/reconciliation thật mà vẫn không tạo được row, không tiêu tốn thêm thời gian sửa report: giữ `Relation latency: NOT VERIFIED` và ghi chính xác blocker.

### Bước 2 — Loại bỏ SQL EXPLAIN copy trong benchmark

Hiện `tests/search_benchmark.rs` có `relation_plans` với năm câu SQL tự viết. Không mở rộng hoặc chỉnh tiếp mảng này.

Trong `src/modules/code_index/search_repository.rs`, tạo helper nội bộ dùng chung cho production và EXPLAIN:

```text
relation allowlist cố định
fixed table mapping
production SQL shape
bind project_id/source_path/limit
```

Đường triển khai nhanh nhất được chấp nhận:

```text
builder tạo SQL production không có EXPLAIN
fetch_related dùng builder để execute
một helper repository nội bộ tạo EXPLAIN bằng cách prepend `EXPLAIN ` vào SQL builder
benchmark gọi helper đó
```

Không copy lại `SELECT/JOIN/WHERE` trong test. Không nhận table name từ user/environment.

Giữ nguyên các guards production hiện tại:

```text
project_id ở relation và mọi join
source path
relation-specific target joins
metadata project join
status/publication/index/graph/resolver guards
checksum guards của tests/current evidence
ORDER BY e.id
LIMIT bind
```

Nếu việc expose helper cho integration test làm code phức tạp hoặc không an toàn, cho phép viết unit test trong `search_repository.rs` cho builder và chỉ dùng production builder ở đó. Điều kiện bắt buộc vẫn là benchmark không có SQL relation duplicate.

### Bước 3 — Sửa accounting benchmark tối thiểu

Giữ `JoinSet`, `Semaphore` và `InFlightGuard` hiện có. Chỉ sửa phần còn sai:

```text
không dùng expect cho JoinSet/request result
đếm search error
đếm timeout
đếm join/panic error
in_flight guard phải Drop cả khi error/timeout
```

Thu thập task result theo dạng:

```text
success { elapsed, response }
request_error
request_timeout
join_error
```

Sau vòng join:

```text
assert errors == 0
assert timeouts == 0
assert join_errors == 0
assert samples == repetitions
assert actual_in_flight_max <= concurrency
```

Không làm lại toàn bộ benchmark architecture. Không thêm load generator mới.

## 3. Tách fixture khỏi workload

Thứ tự trong test phải là:

```text
create project
seed normal benchmark files
seed relation files
reconcile/publish relation fixture
verify related row
capture seed/relation EXPLAIN
run latency cases
cleanup only benchmark project
```

Không gọi `reconcile_project` trong mỗi sample. Không mutate database trong lúc `JoinSet` đang chạy.

## 4. Acceptance nhanh

Coder chỉ cần chứng minh các dòng sau bằng fresh output:

```text
relation_rows > 0
related_count > 0
errors=0
timeouts=0
join_errors=0
samples == repetitions
actual_in_flight_max <= configured_concurrency
seed EXPLAIN non-empty
five relation EXPLAIN non-empty
search_code pass
search_api pass
```

Các cấu hình benchmark:

```text
default: files=20 symbols=2 repetitions=10 concurrency=1
smoke: files=30 symbols=3 repetitions=12 concurrency=2
upper: files=500 symbols=20 repetitions=100 concurrency=16
```

Nếu thời gian CI quá lâu, chạy default và smoke trước để sửa code; chỉ chạy upper sau khi hai run đầu pass. Không đổi bound để né lỗi.

## 5. Validation bắt buộc

Sau khi sửa code:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Không cập nhật report trước khi benchmark chạy đến exit.

## 6. Cập nhật report sau code pass

Chỉ khi fresh output chứng minh đủ điều kiện:

```text
Relation fixture correctness: PASS — production/index/reconciliation path
Relation latency: PASS bounded — related rows present
Exact production fetch_related SQL parity: PASS — shared builder
Actual concurrent execution: PASS bounded — measured in-flight bound
```

Nếu chỉ concurrency/accounting pass mà hai điểm chính chưa pass, giữ:

```text
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
```

Sửa các status mâu thuẫn trong `report.md` sau cùng. Không để phần cũ nói `actual concurrent execution chưa triển khai` nếu fresh benchmark đã chứng minh runner thật; cũng không đổi relation/parity thành PASS nếu chưa có output tương ứng.

Cập nhật `benchmark-report.md` và `report.md` cùng ngày với fresh run. `query-plan-report.md` chỉ đổi parity status khi builder đã dùng chung thật.

Không claim:

```text
Phase 4 full PASS
production SLO PASS
remote CI PASS
```

## 7. Không mở thêm việc

Giữ nguyên:

```text
FULLTEXT/projection: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không thêm dependency, không thêm MCP, không sửa CLI/HTTP adapter, không xóa dữ liệu ngoài project fixture.

## 8. Handoff ngắn cho coder

```text
1. Sửa tests/search_benchmark.rs để tạo relation row qua production path.
2. Chạy benchmark default; nếu related vẫn bằng 0 thì sửa fixture trước, không sửa report.
3. Tách shared relation SQL builder trong search_repository.rs.
4. Đổi EXPLAIN benchmark dùng builder, xóa relation_plans SQL copy.
5. Hoàn thiện counters/JoinSet error handling nếu còn thiếu.
6. Chạy search_code, search_api, benchmark và full targets.
7. Chỉ khi output pass mới cập nhật ba report.
```

Kết luận:

```text
Revision 10: EXECUTE CODE CHANGES NOW
Priority 1: real relation fixture
Priority 2: shared production/EXPLAIN query shape
Priority 3: truthful benchmark accounting
No more investigation-only revisions
```
