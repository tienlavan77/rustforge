# Code Search — Last Phase Revision 6
## Hướng dẫn hoàn tất evidence còn thiếu sau query-plan report

> Ngày: 2026-12-07
>
> Report chính: `docs/search-code/last-phase/report.md`
>
> Query-plan evidence: `docs/search-code/last-phase/query-plan-report.md`
>
> Benchmark evidence: `docs/search-code/last-phase/benchmark-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-5.md`
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải closure report.

## 1. Trạng thái hiện tại

Benchmark và query-plan đã có báo cáo chuyên biệt; các báo cáo này được dùng làm evidence nguồn:

```text
docs/search-code/last-phase/benchmark-report.md
docs/search-code/last-phase/query-plan-report.md
```

Query-plan shape evidence đã có báo cáo riêng và được chấp nhận ở bounded scope:

```text
seed query-plan: PASS bounded
relation query-plan shapes: PASS bounded
  imports
  dependencies
  calls
  references
  tests
EXPLAIN failures: fail benchmark, không tạo summary rỗng
```

Evidence này được ghi tại:

```text
docs/search-code/last-phase/query-plan-report.md
```

Benchmark report hiện có ghi nhận:

```text
fresh default run: PASS
bounded smoke: PASS
upper clamp: PASS
Benchmark baseline: PASS bounded
Scale optimization: DEFERRED
```

Các capability vẫn chưa đóng:

```text
MVP shared code search: PASS theo targeted local evidence
CLI code search: PASS theo targeted local evidence
HTTP code search: PASS theo targeted local evidence
CLI/HTTP parity: PASS
Project isolation/relation guards: PASS theo search_code
Benchmark execution: PASS bounded
Benchmark methodology: PARTIAL
Exact production fetch_related SQL parity: NOT VERIFIED — representative shapes only
Relation fixture correctness/latency trong benchmark: NOT VERIFIED — relation rows unavailable
Actual concurrent execution: NOT IMPLEMENTED
FULLTEXT/projection optimization: DEFERRED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
Remote CI exact SHA: NOT VERIFIED trong run hiện tại
Last phase: OPEN
```

Không được diễn giải `query-plan shape PASS bounded` thành production scale PASS hoặc Phase 4 full PASS.

## 2. Mục tiêu Revision 6

Revision 6 không thu thập lại query-plan đã có. Mục tiêu là xử lý đúng phần còn thiếu:

```text
1. giữ query-plan-report.md làm source evidence chuyên biệt;
2. xác minh report chính và query-plan report không mâu thuẫn;
3. phân biệt representative plan với exact production SQL parity;
4. tạo relation fixture hợp lệ chỉ khi cần claim relation latency;
5. hoặc ghi rõ relation latency NOT VERIFIED/BLOCKED nếu fixture không khả dụng;
6. phân loại actual concurrency trung thực;
7. chỉ mở production optimization khi đủ measured gate;
8. giữ cursor/cache/MCP ngoài phạm vi khi chưa có requirement.
```

## 3. File boundary

Các file cần đối chiếu:

```text
docs/search-code/last-phase/report.md
docs/search-code/last-phase/query-plan-report.md
tests/search_benchmark.rs
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
tests/search_code.rs
tests/search_api.rs
```

Giữ nguyên shared path:

```text
CLI  -> SearchRequest -> code_search::search -> SearchResponse
HTTP -> SearchRequest -> code_search::search -> SearchResponse
```

Không thêm SQL riêng vào:

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Không xóa hoặc ghi đè thay đổi hiện tại trong `tests/search_benchmark.rs`.

## 4. Report consistency

`report.md` phải tham chiếu trực tiếp:

```text
Query-plan evidence: docs/search-code/last-phase/query-plan-report.md
```

Status matrix phải tách riêng:

```text
Benchmark execution: PASS bounded
Benchmark methodology: PARTIAL
Query-plan shape evidence: PASS bounded
Exact production fetch_related SQL parity: NOT VERIFIED
Relation correctness: PASS theo search_code tests
Relation latency: NOT VERIFIED/BLOCKED nếu benchmark không có relation rows
Configured concurrency: PASS bounded
Actual concurrent execution: NOT IMPLEMENTED
```

Không để lại các dòng mâu thuẫn như:

```text
EXPLAIN evidence: NOT IMPLEMENTED
Query-plan: NOT IMPLEMENTED
```

nếu đang nói về seed và năm relation shapes đã capture. Nếu muốn nói về exact production SQL parity chưa có, phải ghi đúng capability đó thay vì ghi toàn bộ query-plan là `NOT IMPLEMENTED`.

## 5. Exact production SQL parity

`query-plan-report.md` hiện ghi rõ:

```text
Exact production fetch_related SQL parity: representative shapes only, not claimed exact
```

Không được nâng status này thành `PASS` chỉ vì cùng table hoặc cùng source join.

Nếu cần mở parity implementation, đối chiếu:

```text
src/modules/code_index/search_repository.rs::fetch_rows
src/modules/code_index/search_repository.rs::fetch_related
```

Các predicate/join cần xem xét:

```text
e.project_id = ?
sf.project_id = e.project_id
sf.path = ?
relation-specific target joins
resolution/publication guards
checksum guards khi current-only
bounded LIMIT
```

Nếu production query được xây dựng động, chỉ được tách query builder nội bộ với relation enum allowlist. Không nhận raw table/relation name từ user hoặc environment.

Nếu chưa tách builder và chưa chứng minh exact parity, giữ:

```text
Exact production query parity: NOT VERIFIED
Representative query-plan: PASS bounded
```

## 6. Relation fixture và latency

Phải phân biệt ba lớp evidence:

```text
Plan evidence
  EXPLAIN chạy và trả metadata.

Correctness evidence
  search_code chứng minh relation scope/status/checksum behavior.

Latency evidence
  benchmark thực sự trả related rows và đo related query.
```

Báo cáo query-plan hiện ghi:

```text
Relation fixture rows: unavailable in this benchmark
No relation correctness/latency claim is made
```

Do đó không được claim relation latency PASS.

Chỉ tạo relation fixture cho benchmark nếu có thể đi qua accepted production/index/reconciliation path và bảo đảm:

```text
source và target/test cùng project
relation row tồn tại
publication/version phù hợp
checksum current
search response có related row
project isolation vẫn pass
cleanup bind đúng project_id
```

Nếu môi trường không hỗ trợ fixture:

```text
query-plan shape: PASS bounded
relation correctness: PASS theo search_code tests riêng
relation latency: NOT VERIFIED hoặc BLOCKED
```

Không sửa production rows hoặc xóa dữ liệu để tạo benchmark PASS.

## 7. Benchmark methodology

Benchmark hiện có configuration bounded:

```text
SEARCH_BENCHMARK_FILES: max 500
SEARCH_BENCHMARK_SYMBOLS_PER_FILE: 1..=20
SEARCH_BENCHMARK_REPETITIONS: max 100
SEARCH_BENCHMARK_CONCURRENCY: 1..=16
```

Đây là evidence về bound, không phải evidence về concurrent execution.

Nếu benchmark vẫn chạy vòng lặp tuần tự:

```text
Configured concurrency: PASS bounded
Actual concurrent execution: NOT IMPLEMENTED
```

Chỉ triển khai actual concurrency khi cần requirement rõ ràng và có:

```text
Tokio tasks bounded
Semaphore hoặc bound tương đương
per-request timeout
error/timeout counters
response correctness assertions
fixture không mutate trong lúc đo
```

Không biến benchmark thành unbounded load test hoặc DoS test.

Warm/cold status cũng phải trung thực:

```text
process/pool mới không tự chứng minh database cold
warm-up phải tách khỏi percentile
```

## 8. Production optimization gate

Không thêm hoặc sửa:

```text
FULLTEXT
projection
index
query rewrite
cache
cursor
```

chỉ vì query-plan có rows estimate lớn.

Optimization chỉ được mở khi có đủ:

```text
representative workload
measured latency/SLO degradation
query-plan bottleneck rõ ràng
before/after correctness evidence
before/after latency/plan evidence
project/stale/checksum/publication guards không đổi
```

Nếu chưa đủ:

```text
FULLTEXT/projection/index optimization: DEFERRED
production search query change: không thực hiện
```

## 9. Fresh regression validation

Nếu chỉ cập nhật documentation, không claim test mới. Nếu code benchmark hoặc production code thay đổi, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi riêng:

```text
passed
failed
ignored
blocked/not-run
benchmark configuration
relation fixture status
configured versus actual concurrency
```

Nếu production/shared repository code thay đổi, chỉ claim release evidence sau remote CI exact head SHA match.

## 10. Cursor, cache và MCP

Giữ nguyên status:

```text
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không tạo fake MCP tool, không thêm cursor/cache fields speculative và không thêm MCP dependency trong Revision 6.

## 11. Review gates

### Must fix

```text
report ghi query-plan NOT IMPLEMENTED dù query-plan-report đã có bounded evidence
representative plan bị claim là exact production parity
related=0 nhưng claim relation latency PASS
configured concurrency bị claim là actual concurrent execution
relation fixture cleanup chạm project khác
optimization bỏ project/stale/checksum/publication guard
production query đổi nhưng không chạy search_code/search_api
```

### Should fix

```text
report không tham chiếu query-plan-report.md
không tách plan/correctness/latency evidence
không ghi rõ relation fixture unavailable
không phân biệt configured và actual concurrency
không ghi remote CI exact SHA status
```

## 12. Acceptance decision

Revision 6 chỉ được đóng khi:

```text
report.md và query-plan-report.md nhất quán
query-plan shape evidence được tham chiếu đúng
exact production parity được phân loại NOT VERIFIED nếu chưa chứng minh
relation latency không bị claim khi relation rows unavailable
actual concurrency được ghi NOT IMPLEMENTED nếu benchmark tuần tự
search_code/search_api không regression khi code thay đổi
cursor/cache/MCP giữ đúng DEFERRED/NOT OPENED
```

Status hợp lệ:

```text
PASS bounded — query-plan shapes và MVP evidence đủ trong scope
PARTIAL — exact parity, relation latency hoặc methodology còn thiếu
BLOCKED — environment không cho tạo evidence cần thiết
```

Status hiện tại nên giữ:

```text
Query-plan shape evidence: PASS bounded
Exact production SQL parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Actual concurrent execution: NOT IMPLEMENTED
Overall last phase: OPEN
```

## 13. Handoff implementation

Nếu còn code task, agent thực hiện theo thứ tự:

```text
1. đọc report.md và query-plan-report.md;
2. không thu thập lại EXPLAIN shape đã có nếu không có regression;
3. quyết định có cần relation fixture latency hay không;
4. nếu không có fixture, ghi NOT VERIFIED/BLOCKED trung thực;
5. xác nhận benchmark concurrency thực tế;
6. chỉ mở exact query parity/optimization khi có requirement và evidence;
7. chạy regression nếu code thay đổi;
8. cập nhật report chính với status matrix nhất quán.
```

Kết luận handoff:

```text
Revision 6: READY FOR IMPLEMENTATION/REVIEW
MVP CLI/HTTP: PASS theo targeted evidence
Query-plan shapes: PASS bounded
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Actual concurrency: NOT IMPLEMENTED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
