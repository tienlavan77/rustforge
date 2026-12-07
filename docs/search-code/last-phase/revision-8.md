# Code Search — Last Phase Revision 8
## Hướng dẫn coder triển khai code, không dừng ở điều tra

> Ngày: 2026-12-07
>
> Báo cáo tổng hợp: `docs/search-code/last-phase/report.md`
>
> Benchmark evidence: `docs/search-code/last-phase/benchmark-report.md`
>
> Query-plan evidence: `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-7.md`
>
> Trạng thái: IMPLEMENTATION TASK — coder phải sửa code và test; không chỉ thu thập thêm ghi chú.

## 1. Mục tiêu Revision 8

Revision 7 đã xác định bounded evidence hiện có, nhưng chưa đóng được ba khoảng trống kỹ thuật:

```text
1. SEARCH_BENCHMARK_CONCURRENCY chỉ được parse/clamp/report; benchmark vẫn chạy tuần tự.
2. Benchmark không tạo được relation rows nên không đo được include_related latency.
3. EXPLAIN trong benchmark dùng representative SQL, chưa dùng chung query shape với production fetch_related.
```

Revision 8 yêu cầu triển khai các phần có thể sửa an toàn trong codebase hiện tại. Không chấp nhận kết quả chỉ là:

```text
đọc thêm file
ghi thêm report
đổi status thành PASS mà không có test/code evidence
```

Nếu một hạng mục không thể triển khai an toàn trong môi trường hiện tại, coder phải để nguyên status `NOT VERIFIED`/`NOT IMPLEMENTED`, ghi blocker cụ thể trong report và không giả vờ hoàn thành.

## 2. File boundary bắt buộc

### Production code

```text
src/modules/code_index/search_repository.rs
src/modules/tools/code_search.rs
```

### Benchmark/test code

```text
tests/search_benchmark.rs
tests/search_code.rs
```

### Documentation sau khi code đã pass

```text
docs/search-code/last-phase/benchmark-report.md
docs/search-code/last-phase/query-plan-report.md
docs/search-code/last-phase/report.md
```

Không thêm SQL search vào:

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

CLI và HTTP tiếp tục gọi shared `SearchRequest`/`SearchResponse`.

## 3. Việc 1 — Tách query shape production để EXPLAIN dùng đúng SQL

### 3.1. Vấn đề cần sửa

Production `fetch_related` hiện xây dựng SQL động trong `src/modules/code_index/search_repository.rs::fetch_related`, còn `tests/search_benchmark.rs` tự viết năm câu EXPLAIN đại diện. Hai bên có thể khác nhau ở:

```text
relation table
source/target join
symbol join
publication/status guard
checksum guard
resolver guard
projection
ORDER BY/LIMIT
```

Không được claim exact parity nếu benchmark tiếp tục có SQL copy riêng.

### 3.2. Cách triển khai bắt buộc

Tạo một query-shape builder nội bộ trong `search_repository.rs`, hoặc một module nội bộ cùng boundary, có contract tương đương:

```rust
struct RelatedQueryShape {
    sql: String,
    binds: RelatedQueryBinds,
}
```

Tên/type có thể khác, nhưng production fetch và benchmark phải lấy SQL từ cùng một nguồn. Builder phải nhận relation đã được allowlist bằng enum hoặc match cố định; tuyệt đối không nhận raw table name từ user, environment hoặc benchmark input.

Builder phải giữ đủ invariants:

```text
project_id bind
source_path bind
relation allowlist
source file project join
target file project join
symbol project join
publication/status guards khi include_non_resolved=false
checksum guards cho relation tests/current evidence
resolver/index/graph revision guards
ORDER BY e.id
bounded LIMIT bind
```

Không được giải quyết parity bằng cách bỏ guard khỏi production query hoặc bằng cách làm benchmark EXPLAIN đơn giản hơn production.

### 3.3. API nội bộ được phép

Có thể tách thành hai hàm nội bộ:

```text
related_query_shape(project scope, relation, include_non_resolved, limit)
fetch_related(...): execute shape SQL và bind values
explain_related(...): benchmark/test execute cùng shape SQL với EXPLAIN prefix
```

Nếu SQL builder trả về query không có `EXPLAIN`, benchmark chỉ được thêm `EXPLAIN ` ở boundary test sau khi query đã được tạo từ builder; không copy lại phần `SELECT/JOIN/WHERE`.

Nếu SQLx query binding cần abstraction khác, ưu tiên helper nội bộ hoặc query builder an toàn. Không dùng format string cho giá trị bind. Chỉ phần SQL fragment cố định từ relation enum được phép format.

### 3.4. Test bắt buộc

Thêm test chứng minh mỗi relation được map đến đúng fixed table/shape:

```text
imports
 dependencies
calls
references
tests
```

Test phải fail nếu:

```text
relation không nằm trong allowlist
project predicate bị thiếu
source path predicate bị thiếu
LIMIT bị thiếu
```

Không coi việc EXPLAIN trả `ref` là đủ để chứng minh parity; parity phải đến từ shared query shape.

## 4. Việc 2 — Tạo relation fixture qua production/index path

### 4.1. Mục tiêu

Benchmark case `related` phải trả được ít nhất một related row hợp lệ. Không insert relation row bằng SQL thủ công chỉ để làm latency pass.

Trong `tests/search_code.rs` đã có pattern dùng:

```rust
replace_file(...)
reconcile_project(...)
search(... include_related=true ...)
```

Benchmark phải dùng cùng production/index/reconciliation path.

### 4.2. Fixture tối thiểu

Trong `tests/search_benchmark.rs`:

```text
seed source file chứa import/call/reference hoặc test relationship hợp lệ
seed target file cùng project
reconcile_project(&pool, scope).await
đặt publication/index metadata theo path production hiện có
chạy search với include_related=true và relation rõ ràng
assert related_count > 0
```

Fixture phải giữ:

```text
source và target cùng project_id
checksum current
publication/version phù hợp
resolution_status phù hợp
relation query trả row
project cleanup chỉ chạm project benchmark
```

Ưu tiên relation `imports` hoặc `calls` nếu đó là relation được parser/reconciliation tạo ổn định trong fixture hiện tại. Nếu cần chọn relation cụ thể, dùng relation allowlist hiện có, không mở relation tùy ý.

### 4.3. Không được làm

```text
không INSERT trực tiếp vào code_index_imports/dependencies/calls/references/tests chỉ để tạo latency
không UPDATE relation status để che lỗi reconciliation
không tắt stale/checksum/publication guard
không xóa project khác khi cleanup
không gọi related=0 là relation latency evidence
```

### 4.4. Assertion bắt buộc

Benchmark phải phân biệt rõ:

```text
fixture relation created: true/false
related result count
relation latency case có dữ liệu hay không
```

Với môi trường không tạo được relation qua production path, test phải fail với thông báo rõ ràng hoặc đánh dấu blocked theo harness hiện có; không silently pass với `related=0` rồi cập nhật report thành latency PASS.

Thêm correctness assertion tối thiểu:

```rust
assert!(!response.results.is_empty());
assert!(response.results.iter().any(|result| !result.related.is_empty()));
```

## 5. Việc 3 — Triển khai actual bounded concurrency

### 5.1. Vấn đề cần sửa

`SEARCH_BENCHMARK_CONCURRENCY` hiện chỉ được clamp và in ra. Nó không điều khiển số request chạy đồng thời. Coder phải chọn một trong hai kết quả hợp lệ:

```text
A. triển khai concurrency thật và đo được;
B. nếu môi trường/test contract không cho phép, giữ NOT IMPLEMENTED và không claim đã hoàn tất.
```

Revision 8 ưu tiên phương án A.

### 5.2. Contract triển khai

Trong `tests/search_benchmark.rs`, tạo bounded concurrent workload bằng Tokio:

```text
Semaphore hoặc bounded stream
concurrency từ 1..=16 sau clamp
mỗi task chạy một SearchRequest độc lập
per-request timeout
đếm errors và timeouts
thu thập latency của request hoàn tất
assert response correctness cho từng request
```

Không dùng unbounded `tokio::spawn` cho toàn bộ repetitions. Không mutate fixture trong lúc đo. Fixture phải được tạo và publish trước khi bắt đầu samples.

Có thể dùng `JoinSet`, `Semaphore`, `FuturesUnordered` hoặc helper tương đương; chọn idiom phù hợp codebase.

### 5.3. Kết quả phải phân biệt

In output theo shape rõ ràng:

```text
mode=sequential|concurrent
configured_concurrency=N
actual_in_flight_max=N
samples=N
errors=N
timeouts=N
results=N
related=N
```

`actual_in_flight_max` phải được đo bằng atomic counter hoặc cơ chế tương đương, không được gán bằng giá trị config.

Nếu `concurrency=1`, mode concurrent vẫn phải chạy qua cùng bounded runner nhưng expected max in-flight là 1.

### 5.4. Correctness trong concurrent mode

Mỗi response phải kiểm tra:

```text
response.project_id == fixture project_id
result count/related count phù hợp với fixture
không có row từ project khác
không có panic hoặc silently dropped task
```

Một task lỗi hoặc timeout phải được tính vào counter và làm benchmark fail nếu contract yêu cầu tất cả samples thành công. Không bỏ qua lỗi để percentile trông tốt hơn.

## 6. Không mở các capability ngoài task

Revision 8 không triển khai speculative:

```text
FULLTEXT/projection/index rewrite
cursor pagination
cache
MCP code-search
MCP HTTP/Streamable HTTP
embedding/LLM semantic search
```

Các capability trên tiếp tục giữ:

```text
FULLTEXT/projection: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không thêm dependency mới nếu Tokio/SQLx hiện tại đã đủ.

## 7. Validation bắt buộc sau code change

Chạy và ghi kết quả riêng từng command:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Benchmark phải chạy tối thiểu ba cấu hình:

```text
mặc định
bounded smoke: files=30, symbols=3, repetitions=12, concurrency=2
upper clamp: files=500, symbols=20, repetitions=100, concurrency=16
```

Mỗi run phải kiểm tra:

```text
exit code
passed/failed/ignored
actual_in_flight_max
errors/timeouts
related_count > 0 ở relation case
query-plan capture không rỗng
```

Không ghi `PASS` cho command chưa chạy đến exit. Không tính ignored hoặc blocked test là pass.

Nếu production code thay đổi, phải ghi exact git SHA và chỉ ghi remote CI khi CI thật sự chạy đúng SHA đó.

## 8. Cập nhật reports sau khi code pass

Chỉ cập nhật report sau khi có fresh output.

### Nếu cả ba việc hoàn tất

Có thể cập nhật thành:

```text
Exact production fetch_related SQL parity: PASS — shared production/EXPLAIN query shape
Relation fixture correctness: PASS — production/index/reconciliation path
Relation latency: PASS bounded — fixture trả related rows
Actual concurrent execution: PASS bounded — measured in-flight bound
Benchmark methodology: PASS bounded hoặc PARTIAL nếu cold/remote evidence còn thiếu
```

Không được cập nhật thành production SLO hoặc `Phase 4 full PASS`.

### Nếu chỉ hoàn tất một phần

Giữ status từng phần độc lập:

```text
query-plan shape: PASS bounded
exact production parity: NOT VERIFIED nếu builder chưa dùng chung
relation correctness: PASS trong search_code scope
relation latency: NOT VERIFIED nếu related_count vẫn bằng 0
configured concurrency: PASS bounded
actual concurrency: NOT IMPLEMENTED nếu runner vẫn tuần tự
```

`report.md` phải link và đồng bộ với:

```text
benchmark-report.md
query-plan-report.md
```

Không tạo thêm benchmark report.

## 9. Acceptance criteria của Revision 8

Revision 8 chỉ được đánh dấu implemented khi:

```text
1. production fetch_related và benchmark EXPLAIN dùng chung query shape hoặc có parity test exact tương đương;
2. benchmark relation fixture được tạo qua production/index/reconciliation path;
3. relation case trả related row và có correctness assertion;
4. SEARCH_BENCHMARK_CONCURRENCY điều khiển runner thật, hoặc status vẫn NOT IMPLEMENTED;
5. actual in-flight concurrency được đo, không suy ra từ config;
6. project scope và stale/checksum/publication/resolver guards không regression;
7. search_code và search_api vẫn pass;
8. benchmark default/smoke/upper clamp chạy đến exit thành công;
9. reports chỉ cập nhật theo fresh evidence;
10. không claim production SLO hoặc Phase 4 full PASS.
```

## 10. Handoff cho coder

```text
1. Đọc code hiện tại, sau đó bắt đầu sửa trực tiếp các file trong Section 2.
2. Tách shared related query shape trước; không copy SQL mới vào benchmark.
3. Dùng parser/index/reconciliation thật để tạo relation fixture.
4. Thay sequential benchmark loop bằng bounded Tokio runner có timeout/error accounting.
5. Thêm assertions và output chứng minh relation row/concurrency thật.
6. Chạy toàn bộ validation matrix.
7. Chỉ sau khi test pass mới cập nhật benchmark/query-plan/report.
8. Nếu blocker kỹ thuật thực sự tồn tại, ghi blocker và giữ status chưa verified; không biến điều tra thành PASS.
```

Kết luận Revision 8:

```text
Implementation required: shared query shape, real relation fixture, bounded actual concurrency
No speculative cursor/cache/MCP work
No report-only closure
Final status chỉ được nâng khi có fresh code/test evidence
```
