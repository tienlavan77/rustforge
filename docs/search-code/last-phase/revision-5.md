# Code Search — Last Phase Revision 5
## Hướng dẫn hoàn tất benchmark evidence và quyết định closure

> Ngày: 2026-12-06
>
> Report nguồn: `docs/search-code/last-phase/report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-4.md`
>
> Phạm vi: fresh validation, phân loại evidence chính xác và quyết định có thể đóng last phase hay chưa.
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải closure report.

## 1. Đọc report hiện tại

Report hiện tại có các điểm đã ghi nhận:

```text
MVP shared code search: PASS theo targeted local evidence
CLI code search: PASS theo targeted local evidence
HTTP code search: PASS theo targeted local evidence
CLI/HTTP parity: PASS
Project isolation/relation guards: PASS theo test hiện có
Benchmark baseline: PASS bounded
Seed/relation query-plan: PASS bounded theo phần kết luận
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
Last phase: OPEN
```

Nhưng report vẫn còn các phần chưa đồng bộ:

```text
Benchmark methodology: PARTIAL
related=0
actual concurrent execution chưa triển khai
EXPLAIN evidence: NOT IMPLEMENTED ở section chi tiết
exact production SQL parity: chưa verified
relation fixture latency: chưa verified
```

Revision 5 phải kết thúc bằng status phân loại rõ, không được dùng một chữ `PASS` chung cho các evidence khác nhau.

## 2. Mục tiêu Revision 5

```text
1. chạy fresh validation từ working tree hiện tại;
2. xác minh benchmark default và bounded configuration;
3. xác minh seed và relation EXPLAIN không bị nuốt lỗi;
4. phân biệt representative plan với exact production query parity;
5. phân biệt plan evidence với relation correctness/latency evidence;
6. xác nhận actual concurrency hoặc ghi rõ NOT IMPLEMENTED;
7. sửa report consistency;
8. quyết định last phase là PASS bounded, PARTIAL hoặc BLOCKED.
```

Revision 5 không triển khai:

```text
cursor pagination
cache
MCP code-search adapter
embedding/LLM semantic search
FULLTEXT/projection/index optimization nếu chưa có measured bottleneck
```

## 3. Working tree và code boundary

Code benchmark hiện có thay đổi chưa commit tại:

```text
tests/search_benchmark.rs
```

Các thay đổi hiện tại gồm:

```text
SEARCH_BENCHMARK_FILES
SEARCH_BENCHMARK_SYMBOLS_PER_FILE
SEARCH_BENCHMARK_REPETITIONS
SEARCH_BENCHMARK_CONCURRENCY
seed EXPLAIN
five relation EXPLAIN shapes
EXPLAIN errors fail loudly
```

Trước khi chỉnh thêm, phải kiểm tra diff hiện tại và không vô tình xóa thay đổi của agent trước.

Production/shared boundary cần giữ:

```text
src/modules/tools/code_search.rs
src/modules/code_index/search_repository.rs
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Không thêm SQL search riêng vào CLI hoặc HTTP handler.

## 4. Fresh validation bắt buộc

Chạy từng command đến exit và ghi counts:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Benchmark default:

```bash
env -u SEARCH_BENCHMARK_FILES \
   -u SEARCH_BENCHMARK_SYMBOLS_PER_FILE \
   -u SEARCH_BENCHMARK_REPETITIONS \
   -u SEARCH_BENCHMARK_CONCURRENCY \
   cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Expected configuration:

```text
files=20
symbols_per_file=2
repetitions=10
concurrency=1
```

Benchmark bounded configuration:

```bash
SEARCH_BENCHMARK_FILES=30 \
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=3 \
SEARCH_BENCHMARK_REPETITIONS=12 \
SEARCH_BENCHMARK_CONCURRENCY=2 \
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Upper-bound clamp smoke:

```bash
SEARCH_BENCHMARK_FILES=999999 \
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=999999 \
SEARCH_BENCHMARK_REPETITIONS=999999 \
SEARCH_BENCHMARK_CONCURRENCY=999999 \
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Expected maximums:

```text
files <= 500
symbols_per_file <= 20
repetitions <= 100
concurrency <= 16
```

Cuối cùng chạy:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu production/shared repository code thay đổi, cần remote CI và exact head SHA verification trước khi claim release evidence.

## 5. Query-plan evidence

### 5.1. Required shapes

Phải có output hoặc blocker cụ thể cho:

```text
seed_file_access
related_imports
related_dependencies
related_calls
related_references
related_tests
```

Mỗi shape phải:

```text
bind project_id
bind source path/fixture path
bind bounded LIMIT
assert EXPLAIN rows không rỗng
in table/type/key/rows an toàn
fail loudly khi query lỗi
```

Không dùng `unwrap_or_default()` cho EXPLAIN. `key = NULL` là evidence cần ghi lại, không tự động là test failure.

### 5.2. Representative versus exact

Đối chiếu `tests/search_benchmark.rs` với:

```text
src/modules/code_index/search_repository.rs::fetch_rows
src/modules/code_index/search_repository.rs::fetch_related
```

Nếu plan chỉ là query đại diện có:

```text
project scope
source path
relation table
bounded LIMIT
```

nhưng thiếu joins/status/checksum/publication predicates của production query, report chỉ được ghi:

```text
representative query-plan: PASS bounded
exact production query parity: NOT VERIFIED
```

Không ghi `exact parity: PASS` chỉ vì table và source join giống nhau.

### 5.3. Relation semantics

`related_tests` phải giữ semantics riêng của `code_index_tests`; không dùng query generic của imports/calls.

Các query shape phải được kiểm tra về:

```text
e.project_id = ?
sf.project_id = e.project_id
sf.path = ?
current/publication/resolution predicates nếu đo current-only
checksum guards nếu production query sử dụng
LIMIT ?
```

Nếu cần dùng cùng query builder giữa production và EXPLAIN, chỉ dùng relation enum allowlist compile-time. Không nhận raw table/relation name từ user hoặc environment.

## 6. Relation fixture và classification

Phải ghi tách ba loại evidence:

```text
A. Plan evidence
   EXPLAIN chạy và trả metadata.

B. Correctness evidence
   relation fixture tồn tại và search trả đúng relation/scope/status.

C. Latency evidence
   benchmark đo query với related rows thực tế.
```

Report hiện có `related=0`. Do đó mặc định:

```text
plan evidence: có thể PASS bounded
correctness evidence: lấy từ search_code tests
relation latency: NOT VERIFIED
```

Chỉ nâng relation latency lên `PASS` khi có fixture hợp lệ:

```text
source và target cùng project
relation row được tạo qua accepted production/fixture path
publication/version/checksum current
search response có related row
project isolation vẫn pass
```

Nếu environment không tạo được relation fixture, ghi `NOT VERIFIED` hoặc `BLOCKED`, không mutate production data để tạo PASS.

## 7. Concurrency classification

`SEARCH_BENCHMARK_CONCURRENCY` được clamp không đồng nghĩa benchmark chạy đồng thời.

Nếu code vẫn chạy vòng lặp tuần tự:

```text
configured concurrency bound: PASS
actual concurrent execution: NOT IMPLEMENTED
```

Chỉ claim actual concurrent benchmark khi có:

```text
Tokio tasks bounded
Semaphore hoặc cơ chế bound tương đương
per-request timeout
error/timeout counters
response correctness assertions
không mutate fixture khi đang đo
```

Không biến benchmark thành unbounded load test hoặc DoS test.

## 8. Production optimization gate

Không chỉnh query/index/schema chỉ vì EXPLAIN có rows estimate lớn.

Chỉ mở optimization khi có đủ:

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
production search code: không chỉnh
```

## 9. Report update bắt buộc

Cập nhật trực tiếp:

```text
docs/search-code/last-phase/report.md
```

Dùng status matrix thống nhất:

```text
Benchmark execution: PASS/FAIL/BLOCKED
Benchmark methodology: PASS/PARTIAL
Configured concurrency: PASS bounded
Actual concurrent execution: PASS/NOT IMPLEMENTED
Seed query-plan: PASS/FAIL/BLOCKED
Relation query-plan: PASS/PARTIAL/BLOCKED
Exact production query parity: PASS/NOT VERIFIED
Relation correctness: PASS/NOT VERIFIED/BLOCKED
Relation latency: PASS/NOT VERIFIED/BLOCKED
Overall query-plan workstream: PASS/PARTIAL/BLOCKED
```

Xóa hoặc sửa các dòng mâu thuẫn như:

```text
EXPLAIN evidence: NOT IMPLEMENTED
```

nếu fresh validation đã chứng minh plan chạy thành công. Nếu chỉ có representative plan, phải giữ `exact production query parity: NOT VERIFIED`.

Report phải ghi:

```text
command
exit status
passed/failed/ignored
DB/runtime version
fixture size
symbols per file
repetitions
configured versus actual concurrency
all six plan labels
relation fixture status
errors/timeouts
remote CI exact SHA nếu có
```

Không claim:

```text
Phase 4 full PASS
production SLO PASS
relation latency PASS khi related=0
remote CI PASS khi chưa verify exact SHA
```

## 10. Cursor, cache và MCP

Giữ nguyên status:

```text
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không tạo fake MCP tool, không thêm cursor/cache fields speculative và không thêm dependency MCP trong Revision 5.

## 11. Review gates

### Must fix

```text
EXPLAIN error bị nuốt thành empty result
report vừa PASS vừa NOT IMPLEMENTED cho cùng evidence
EXPLAIN thiếu project_id hoặc bounded LIMIT
query-plan generic bị gắn nhãn relation-specific
exact production parity bị claim khi query còn rút gọn
related=0 nhưng claim relation latency PASS
configured concurrency bị claim actual concurrency
raw SQL/table/relation input từ user/environment
production query đổi nhưng không chạy search_code/search_api
```

### Should fix

```text
plan output không deterministic
không ghi DB/runtime version
không tách representative/exact
không ghi relation fixture limitation
không ghi errors/timeouts
```

## 12. Acceptance decision

Revision 5 chỉ được đóng khi:

```text
fresh default benchmark PASS;
fresh bounded benchmark PASS;
upper clamp được xác minh;
search_code không regression;
search_api không regression;
sáu plan labels có output hoặc blocker cụ thể;
EXPLAIN errors fail loudly;
report không còn status mâu thuẫn;
relation fixture/latency limitation được ghi chính xác;
actual concurrency được phân loại trung thực;
cursor/cache/MCP giữ đúng DEFERRED/NOT OPENED.
```

Các kết quả hợp lệ:

```text
PASS bounded — plan evidence đầy đủ, chưa có lý do optimization
PARTIAL — plan evidence có nhưng exact parity/fixture/methodology còn thiếu
BLOCKED — môi trường/schema không tạo được evidence đáng tin cậy
```

Với evidence hiện tại, status an toàn trước fresh validation là:

```text
MVP CLI/HTTP: PASS theo targeted evidence
Benchmark execution: PASS bounded
Benchmark methodology: PARTIAL
Seed/relation plan: reported PASS bounded, cần fresh verify
Exact production query parity: NOT VERIFIED
Relation latency: NOT VERIFIED vì related=0
Actual concurrent execution: NOT IMPLEMENTED
Last phase: OPEN
```

## 13. Handoff implementation

Agent thực hiện theo thứ tự:

```text
1. đọc report và diff hiện tại;
2. chạy default/bounded/upper-clamp benchmark;
3. kiểm tra sáu EXPLAIN shapes và error handling;
4. đối chiếu query shapes với production repository;
5. tạo relation fixture thật hoặc ghi rõ NOT VERIFIED/BLOCKED;
6. xác nhận actual concurrency hoặc giữ NOT IMPLEMENTED;
7. chạy search_code/search_api/full validation;
8. cập nhật report consistency;
9. chỉ mở optimization khi measured gate đạt;
10. giữ cursor/cache/MCP deferred/not opened.
```

Kết luận handoff:

```text
Revision 5: READY FOR IMPLEMENTATION
MVP CLI/HTTP: PASS
Benchmark: PASS bounded / methodology còn PARTIAL
Query-plan: cần fresh verify và report reconciliation
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Actual concurrency: NOT IMPLEMENTED nếu chưa thêm Tokio execution
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
