# Code Search — Last Phase Revision 9
## Hướng dẫn coder hoàn tất phần code còn thiếu

> Ngày: 2026-12-07
>
> Báo cáo tổng hợp: `docs/search-code/last-phase/report.md`
>
> Benchmark evidence: `docs/search-code/last-phase/benchmark-report.md`
>
> Query-plan evidence: `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-8.md`
>
> Trạng thái: IMPLEMENTATION TASK — phải sửa code/test; không chấp nhận report-only investigation.

## 1. Kết luận sau khi đọc các report và code hiện tại

Revision 8 đã được triển khai một phần trong `tests/search_benchmark.rs`:

```text
Tokio JoinSet: đã có
Semaphore bounded: đã có
actual_in_flight_max: đã có
```

Nhưng evidence và code hiện tại vẫn chưa đóng được các điểm sau:

```text
1. Benchmark EXPLAIN vẫn dùng năm câu SQL viết riêng; chưa dùng chung query shape với production fetch_related.
2. Benchmark relation case vẫn trả related=0; chưa có relation fixture qua production/index/reconciliation path.
3. Error/timeout accounting chưa có counter thực tế; task failure đang panic bằng expect.
4. in_flight cleanup không an toàn nếu request timeout hoặc trả lỗi trước dòng fetch_sub.
5. report/query-plan report có dòng đã mô tả concurrency là measured nhưng chưa có fresh evidence đầy đủ cho exact SQL parity và relation latency.
```

Revision 9 yêu cầu coder sửa ba nhóm code trên. Không được chỉ:

```text
đọc thêm source
viết thêm nhận xét
đổi NOT VERIFIED thành PASS
sửa report trước khi test pass
```

Nếu một nhóm không thể hoàn tất an toàn, giữ đúng status `NOT VERIFIED` hoặc `NOT IMPLEMENTED` và ghi blocker sau validation.

## 2. Phạm vi file

### Bắt buộc được phép sửa

```text
src/modules/code_index/search_repository.rs
tests/search_benchmark.rs
tests/search_code.rs
```

### Chỉ cập nhật sau khi code pass

```text
docs/search-code/last-phase/benchmark-report.md
docs/search-code/last-phase/query-plan-report.md
docs/search-code/last-phase/report.md
```

### Không thêm SQL riêng

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

CLI và HTTP phải tiếp tục gọi shared:

```text
SearchRequest -> modules::tools::code_search::search -> SearchResponse
```

## 3. Task A — Dùng chung query shape production và EXPLAIN

### 3.1. Code hiện tại phải được thay thế

`src/modules/code_index/search_repository.rs::fetch_related` đang tạo query production bằng `format!`, trong khi `tests/search_benchmark.rs` có mảng `relation_plans` chứa SQL EXPLAIN riêng. Hai nguồn SQL này không chứng minh exact parity.

Coder phải loại bỏ việc benchmark tự copy năm câu SELECT/JOIN/WHERE relation.

### 3.2. Thiết kế bắt buộc

Tách fixed relation mapping và query construction thành helper nội bộ ở repository boundary. Có thể dùng các type tương tự:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RelatedRelation {
    Imports,
    Dependencies,
    Calls,
    References,
    Tests,
}

struct RelatedQuery {
    sql: String,
    binds: RelatedQueryBinds,
}
```

Tên type có thể khác, nhưng phải đáp ứng:

```text
relation input được parse qua allowlist cố định
không nhận raw table/relation name
production execute và EXPLAIN lấy cùng SQL builder
mọi giá trị người dùng vẫn dùng bind parameter
chỉ SQL fragment cố định từ enum được phép format
```

Production `fetch_related` phải dùng helper này để execute. Benchmark phải gọi một API test-visible an toàn của repository để lấy cùng query shape hoặc một helper `EXPLAIN` nằm cùng repository module.

Không được để benchmark truy cập private internals bằng cách copy lại SQL.

### 3.3. Invariants không được mất

Query shape sau khi tách phải giữ đúng logic production hiện tại, bao gồm:

```text
source file JOIN có sf.project_id=e.project_id
project_id bind ở relation query
sf.path bind
relation-specific target file join
calls/references giữ target/caller symbol join cần thiết
metadata project join
resolution_status/is_broken guards
status='ready' guard khi include_non_resolved=false
graph_index_version=index_version guard
e.index_version=m.index_version guard
resolver_version guard
checksum guards của tests/current relation
ORDER BY e.id
LIMIT bind
```

Không được biến parity thành việc bỏ các guard để làm EXPLAIN dễ hơn.

### 3.4. Test shape bắt buộc

Thêm unit/integration assertion cho cả năm relation:

```text
imports
 dependencies
calls
references
tests
```

Mỗi shape phải chứng minh tối thiểu:

```text
có project predicate
có source path predicate
có bounded LIMIT
có đúng fixed relation table
```

Thêm test reject relation không hợp lệ. Test không được dựa chỉ vào index type `ref`; phải kiểm tra query shape dùng chung hoặc API builder dùng chung.

### 3.5. Query-plan report

Sau khi builder dùng chung và EXPLAIN chạy thành công, report mới được ghi:

```text
Exact production fetch_related SQL parity: PASS — shared query builder
```

Nếu chưa đạt điều kiện này, giữ:

```text
Exact production fetch_related SQL parity: NOT VERIFIED
```

## 4. Task B — Tạo relation fixture bằng production path

### 4.1. Không được seed relation bằng SQL thủ công

Trong benchmark, không được dùng trực tiếp:

```sql
INSERT INTO code_index_imports ...
INSERT INTO code_index_dependencies ...
INSERT INTO code_index_calls ...
INSERT INTO code_index_references ...
INSERT INTO code_index_tests ...
```

Relation phải được tạo qua parser/index/reconciliation path đã được test trong `tests/search_code.rs`.

### 4.2. Fixture đề xuất

Mở rộng fixture trước workload:

```text
source: src/service.rs
  use crate::functions::load;
  pub fn run() { load(); }

target: src/functions.rs
  pub fn load() {}
```

Dùng các hàm production hiện có:

```rust
parse_scanned_file(...)
replace_file(...)
reconcile_project(&pool, scope).await
```

Nếu parser/reconciler trong codebase yêu cầu module file khác, dùng đúng pattern đã pass trong `tests/search_code.rs`; không tự viết SQL thay thế.

Sau reconciliation, phải xác minh bằng `search`:

```rust
SearchRequest {
    project_id: id,
    query: "run".into(),
    include_related: true,
    relation: Some("imports".into()),
    ..
}
```

Có thể dùng `calls` nếu đó là relation được reconciler tạo ổn định hơn, nhưng relation phải thuộc allowlist.

### 4.3. Assertions bắt buộc

Trước khi đo latency:

```rust
assert!(!response.results.is_empty());
assert!(
    response.results.iter().any(|result| !result.related.is_empty()),
    "benchmark relation fixture must produce at least one related row"
);
```

Ghi ra output an toàn:

```text
relation_fixture=production_path
relation=imports|calls
relation_fixture_rows=N
```

Không log raw source ngoài fixture label, secret, `DATABASE_URL` hoặc dữ liệu nhạy cảm.

Nếu fixture không tạo được relation, benchmark phải fail rõ ràng tại fixture setup. Không tiếp tục đo và không in `relation latency PASS` khi `related_count=0`.

### 4.4. Scope và cleanup

Fixture phải bảo đảm:

```text
source/target cùng project_id
metadata publication đúng revision
checksum current
resolution status phù hợp
cleanup chỉ DELETE project benchmark
```

Không mutate hoặc delete project khác để làm test pass.

## 5. Task C — Sửa concurrency runner cho accounting đúng

### 5.1. Vấn đề hiện tại

Runner hiện có `JoinSet`/`Semaphore`, nhưng:

```text
errors/timeouts được in cố định là 0
JoinSet task failure dùng expect/panic
in_flight.fetch_sub chỉ chạy trên success path
```

Điều này không phải error/timeout accounting đáng tin cậy.

### 5.2. Tạo guard cleanup

Dùng guard nội bộ hoặc cấu trúc `Drop` tương đương để luôn giảm in-flight khi task kết thúc:

```rust
struct InFlightGuard {
    current: Arc<AtomicUsize>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.current.fetch_sub(1, Ordering::SeqCst);
    }
}
```

Guard phải được tạo ngay sau `fetch_add` và sống đến cuối task, bao gồm:

```text
success
search error
timeout
panic/join error
```

Không dùng `fetch_sub` chỉ sau `.await??`.

### 5.3. Result type và counters

Tạo result nội bộ có thể phân biệt:

```text
success { elapsed, response }
search_error
 timeout
join_error
```

Khi thu thập `JoinSet`:

```text
errors += 1 cho search error
 timeouts += 1 cho timeout
join_errors += 1 cho join/panic
samples chỉ chứa request thành công
```

Không được dùng `expect` để biến lỗi request thành panic rồi in `errors=0`.

Sau khi thu thập phải assert:

```text
errors == 0
timeouts == 0
join_errors == 0
samples == repetitions
```

nếu benchmark contract yêu cầu workload hoàn tất toàn bộ. Nếu intentionally cho phép lỗi, phải nêu rõ threshold trong code và report; không dùng implicit success.

### 5.4. Bounded concurrency proof

Giữ các kiểm tra:

```text
configured_concurrency nằm trong 1..=16
actual_in_flight_max <= configured_concurrency
actual_in_flight_max >= 1 khi có sample thành công
```

Để test concurrency > 1 không bị chạy giả tuần tự, dùng barrier hoặc workload đủ dài để cho nhiều task overlap; không gán `actual_in_flight_max = concurrency`.

Output phải lấy giá trị đo thật:

```text
mode=concurrent
configured_concurrency=N
actual_in_flight_max=M
samples=N
errors=0
timeouts=0
join_errors=0
```

## 6. Task D — Tách fixture setup khỏi measurement

Không tạo hoặc mutate fixture bên trong vòng đo. Thứ tự bắt buộc:

```text
1. create project
2. seed files qua parser/index
3. reconcile/publish graph
4. verify relation response có row
5. capture EXPLAIN từ shared query shape
6. chạy sequential/concurrent samples
7. cleanup project-scoped
```

Nếu test có nhiều case, fixture phải bất biến trong lúc các case chạy. Không để cleanup chạy nếu task benchmark còn đang dùng pool/project.

## 7. Validation bắt buộc

Sau khi sửa code, chạy đến exit và ghi riêng kết quả:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Benchmark tối thiểu chạy:

```text
default: files=20, symbols=2, repetitions=10, concurrency=1
smoke: files=30, symbols=3, repetitions=12, concurrency=2
upper clamp: files=500, symbols=20, repetitions=100, concurrency=16
```

Mỗi run phải có evidence:

```text
relation_fixture_rows > 0
actual_in_flight_max <= configured_concurrency
errors=0
timeouts=0
join_errors=0
samples == repetitions
seed EXPLAIN không rỗng
năm relation EXPLAIN không rỗng
```

Không tính ignored, blocked hoặc command chưa exit là PASS.

## 8. Cập nhật report theo kết quả thật

### Chỉ được nâng status khi đủ evidence

Nếu Task A, B, C đều pass:

```text
Exact production fetch_related SQL parity: PASS — shared query shape
Relation fixture correctness: PASS — production/index/reconciliation path
Relation latency: PASS bounded — related rows present
Actual concurrent execution: PASS bounded — measured in-flight bound
Benchmark methodology: PASS bounded hoặc PARTIAL nếu còn thiếu cold/remote evidence
```

Nếu thiếu bất kỳ điều kiện nào, giữ status tương ứng:

```text
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Actual concurrent execution: NOT IMPLEMENTED hoặc PARTIAL
```

Cập nhật cả ba file theo cùng fresh run:

```text
benchmark-report.md
query-plan-report.md
report.md
```

Không tạo benchmark report thứ hai. Không xóa historical evidence.

Dù mọi bounded task pass, vẫn không được viết:

```text
Phase 4 full PASS
production SLO PASS
remote CI PASS
```

trừ khi có evidence đúng nghĩa cho từng claim.

## 9. Acceptance criteria Revision 9

Revision 9 chỉ được xem là hoàn tất khi:

```text
1. benchmark không còn copy relation SQL độc lập với production;
2. production và EXPLAIN dùng chung query builder/shape;
3. relation fixture được tạo qua parser/index/reconciliation;
4. related case trả ít nhất một row;
5. errors/timeouts/join errors là counters thực tế;
6. in-flight counter cleanup đúng trên success/error/timeout/panic;
7. actual_in_flight_max được đo và không vượt bound;
8. search_code và search_api không regression;
9. default/smoke/upper benchmark chạy đến exit thành công;
10. report chỉ nâng status theo fresh output;
11. cursor/cache/MCP/FULLTEXT vẫn không bị mở speculative;
12. không claim Phase 4 full PASS hoặc production SLO.
```

## 10. Handoff trực tiếp cho coder

```text
1. Không bắt đầu bằng việc sửa report.
2. Sửa shared query builder trong search_repository.rs.
3. Đổi benchmark EXPLAIN sang dùng đúng builder/API đó.
4. Tạo relation fixture qua replace_file + reconcile_project.
5. Sửa runner để có result enum, counters và cleanup guard.
6. Thêm assertions để related_count > 0 và samples/errors đúng.
7. Chạy validation matrix và ba benchmark configurations.
8. Đối chiếu output với acceptance criteria.
9. Chỉ sau đó cập nhật benchmark-report.md, query-plan-report.md và report.md.
10. Nếu còn blocker, ghi blocker cụ thể và giữ status chưa verified.
```

Kết luận:

```text
Revision 9: CODE IMPLEMENTATION REQUIRED
Remaining focus: exact query-shape parity, real relation fixture, truthful error/timeout accounting
No report-only closure
No speculative cursor/cache/MCP/optimization work
```
