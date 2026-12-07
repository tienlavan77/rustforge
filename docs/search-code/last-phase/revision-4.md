# Code Search — Last Phase Revision 4
## Hướng dẫn hoàn thiện query-plan evidence và chuẩn bị closure

> Ngày: 2026-12-06
>
> Report nguồn: `docs/search-code/last-phase/report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-3.md`
>
> Phạm vi: xác minh fresh evidence, sửa report consistency và đóng các gap còn lại trước khi quyết định release.
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải closure report.

## 1. Trạng thái hiện tại

Report hiện tại ghi nhận:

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

Nhưng report vẫn còn các section cũ ghi:

```text
EXPLAIN evidence: NOT IMPLEMENTED
EXPLAIN relation query evidence: NOT IMPLEMENTED
Query-plan/EXPLAIN evidence: NOT IMPLEMENTED
```

Revision 4 phải giải quyết consistency này bằng fresh evidence, không chỉ sửa chữ trong report.

## 2. Các finding cần xử lý

### F1 — Report mâu thuẫn

Một capability không được đồng thời có hai status:

```text
PASS bounded
NOT IMPLEMENTED
```

Sau validation phải ghi riêng:

```text
seed query-plan: PASS/FAIL/BLOCKED
relation query-plan: PASS/PARTIAL/BLOCKED
exact production query parity: PASS/NOT VERIFIED
relation fixture correctness: PASS/NOT VERIFIED
relation latency: PASS/NOT VERIFIED
overall query-plan workstream: PASS/PARTIAL/BLOCKED
```

### F2 — EXPLAIN hiện chưa hoàn toàn là production query

`tests/search_benchmark.rs` đã có plan cho seed và năm relation table, nhưng relation query hiện là query rút gọn. Cần đối chiếu với `src/modules/code_index/search_repository.rs`, đặc biệt `fetch_related`:

```text
project_id predicate
source file join
source path predicate
relation-specific target join
resolution/publication predicates
checksum predicates nếu include_non_resolved=false
bounded LIMIT
```

Không claim exact production query-plan parity nếu EXPLAIN bỏ các predicate hoặc join quan trọng.

### F3 — Related fixture chưa chứng minh latency

Benchmark output hiện vẫn có:

```text
related=0
```

Vì vậy chỉ có thể claim:

```text
query-plan shape evidence: có thể PASS nếu EXPLAIN chạy thành công
relation latency evidence: NOT VERIFIED
```

Không dùng plan metadata để suy ra relation query performance khi query không có related rows thực tế.

### F4 — Configured concurrency chưa phải actual concurrency

`SEARCH_BENCHMARK_CONCURRENCY` hiện được parse/clamp và in ra. Nếu benchmark vẫn chạy vòng lặp tuần tự thì chỉ được ghi:

```text
configured concurrency: PASS bounded
actual concurrent execution: NOT IMPLEMENTED
```

Không claim concurrent benchmark PASS nếu chưa có Tokio tasks/semaphore và error/timeout accounting tương ứng.

## 3. Mục tiêu Revision 4

```text
1. chạy fresh validation với benchmark default và bounded config;
2. xác minh sáu query-plan shape không bị nuốt lỗi;
3. đối chiếu plan shape với production repository query;
4. tạo relation fixture thật nếu muốn claim relation latency;
5. phân biệt plan/correctness/latency evidence;
6. cập nhật report không còn status mâu thuẫn;
7. quyết định query-plan workstream là PASS, PARTIAL hoặc BLOCKED;
8. giữ cursor/cache/MCP ngoài phạm vi nếu chưa có gate.
```

Không triển khai FULLTEXT, projection, index optimization, cursor, cache hoặc MCP adapter trong Revision 4 nếu chưa có requirement/gate riêng.

## 4. File boundary

Ưu tiên kiểm tra/chỉnh:

```text
tests/search_benchmark.rs
src/modules/code_index/search_repository.rs
tests/search_code.rs
tests/search_api.rs
docs/search-code/last-phase/report.md
```

Không thêm SQL riêng vào:

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Nếu cần chia sẻ query shape giữa production và EXPLAIN, chỉ thêm helper nội bộ có relation enum allowlist; không nhận raw SQL/table name từ user hoặc environment.

## 5. EXPLAIN error handling và assertions

### 5.1. Không được che lỗi

Mọi EXPLAIN phải fail rõ ràng khi query lỗi:

```rust
.fetch_all(&pool)
.await
.expect("shape=<label> EXPLAIN must succeed")
```

hoặc map lỗi có context tương đương.

Không dùng:

```rust
unwrap_or_default()
```

cho EXPLAIN query, vì lỗi database có thể bị biến thành `summary=[]` rồi bị hiểu nhầm là PASS.

### 5.2. Assertion bắt buộc

Mỗi shape phải assert:

```text
EXPLAIN rows không rỗng
shape label đúng
project_id và bounded LIMIT đã bind
table/access type được in
key null/non-null được ghi nguyên trạng
rows estimate được ghi nếu MariaDB trả về
```

`key = NULL` không tự động là failure; đó là evidence cần ghi lại. EXPLAIN query lỗi hoặc không trả plan mới là failure/blocker.

Các label bắt buộc:

```text
seed_file_access
related_imports
related_dependencies
related_calls
related_references
related_tests
```

## 6. Đối chiếu với production query

### 6.1. Seed search

Seed EXPLAIN phải mô phỏng đúng access shape của `fetch_rows`:

```text
code_index_files
LEFT JOIN code_index_symbols
project_id
language filter nếu đo case language
path prefix nếu đo case path
kind filter nếu đo case kind
bounded LIMIT
```

Nếu chỉ dùng một query đại diện:

```text
report phải ghi representative shape;
không gọi là exact generated SQL;
```

### 6.2. Relation search

Đối chiếu từng relation với `fetch_related`:

```text
imports
  -> code_index_imports

dependencies
  -> code_index_dependencies

calls
  -> code_index_calls + target symbol/file joins

references
  -> code_index_references + target symbol/file joins

tests
  -> code_index_tests với semantics test_file_id riêng
```

Mỗi shape phải giữ các predicate ảnh hưởng đến scope/plan:

```text
e.project_id = ?
sf.project_id = e.project_id
sf.path = ?
LIMIT ?
```

Khi đo current-only relation, plan shape phải phản ánh các publication/resolution/checksum guards liên quan. Nếu benchmark chỉ đo table/source join rút gọn, report phải ghi:

```text
representative relation plan: PASS bounded
exact fetch_related plan parity: NOT VERIFIED
```

Không gắn nhãn `related_tests` cho query generic của imports/calls.

## 7. Relation fixture thật

Nếu muốn nâng từ plan evidence lên relation latency evidence, fixture phải tạo relation qua production path hoặc fixture path đã được test chấp nhận.

Yêu cầu:

```text
source file thuộc project benchmark;
target/test file thuộc cùng project;
relation row tồn tại;
publication/version status phù hợp;
checksum evidence current;
search response trả related row;
project B không xuất hiện.
```

Ưu tiên dùng production parser/index/reconciliation path đã có trong `tests/search_code.rs`. Không insert production relation tùy tiện chỉ để benchmark pass nếu như vậy bypass contract.

Nếu environment không tạo được relation fixture:

```text
relation query-plan: PASS bounded nếu EXPLAIN verified
relation correctness: dùng evidence `search_code` hiện có
relation latency: NOT VERIFIED hoặc BLOCKED
```

Không ghi `related performance PASS` khi output vẫn `related=0`.

## 8. Actual concurrency

Chỉ triển khai trong Revision 4 nếu cần evidence concurrency. Nếu triển khai:

```text
Semaphore giới hạn số request đồng thời;
Tokio tasks bounded;
mỗi task dùng cùng project_id fixture;
per-request timeout bounded;
đếm errors/timeouts;
assert response project_id và result correctness;
không mutate fixture trong lúc đo;
```

Nếu chưa triển khai actual concurrency, không đổi status thành concurrent PASS. Ghi rõ:

```text
configuration clamp: PASS
actual concurrent workload: NOT IMPLEMENTED
```

Không dùng benchmark như production load/DoS test.

## 9. Fresh validation bắt buộc

Chạy tất cả command đến exit:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
env -u SEARCH_BENCHMARK_FILES \
   -u SEARCH_BENCHMARK_SYMBOLS_PER_FILE \
   -u SEARCH_BENCHMARK_REPETITIONS \
   -u SEARCH_BENCHMARK_CONCURRENCY \
   cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
SEARCH_BENCHMARK_FILES=30 \
SEARCH_BENCHMARK_SYMBOLS_PER_FILE=3 \
SEARCH_BENCHMARK_REPETITIONS=12 \
SEARCH_BENCHMARK_CONCURRENCY=2 \
   cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi lại:

```text
exit status
passed/failed/ignored
fixture files/symbols
repetitions
configured concurrency
actual concurrency
query-plan labels
related fixture status
errors/timeouts
```

Nếu production/shared repository code thay đổi, cần remote CI evidence khớp exact head SHA trước khi claim release.

## 10. Report update bắt buộc

Cập nhật trực tiếp:

```text
docs/search-code/last-phase/report.md
```

Sửa các section cũ để status duy nhất và nhất quán. Cấu trúc cuối cùng nên là:

```text
Benchmark execution: PASS/FAIL/BLOCKED
Benchmark methodology: PASS/PARTIAL
Seed query-plan: PASS/FAIL/BLOCKED
Relation query-plan: PASS/PARTIAL/BLOCKED
Exact production query parity: PASS/NOT VERIFIED
Relation fixture correctness: PASS/NOT VERIFIED/BLOCKED
Relation latency: PASS/NOT VERIFIED/BLOCKED
Overall query-plan workstream: PASS/PARTIAL/BLOCKED
```

Acceptance matrix phải dùng cùng status. Không để lại dòng cũ:

```text
EXPLAIN evidence: NOT IMPLEMENTED
```

nếu fresh evidence đã chứng minh seed/relation plan chạy thành công.

Nếu evidence chỉ là representative shape, phải ghi đúng:

```text
Representative query-plan: PASS bounded
Exact production query parity: NOT VERIFIED
```

Final report không được claim:

```text
Phase 4 full PASS
production SLO PASS
relation latency PASS khi related=0
remote CI PASS nếu chưa có exact SHA
```

## 11. Cursor, cache và MCP

Giữ nguyên:

```text
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không thêm request/response fields speculative. Không tạo fake MCP tool. Không thêm optimization chỉ vì query-plan có `rows` estimate lớn.

## 12. Review gates

### Must fix

```text
EXPLAIN error bị biến thành empty plan
report mâu thuẫn PASS và NOT IMPLEMENTED
relation query plan không bind project_id
relation plan không có bounded LIMIT
query shape bỏ current/publication/checksum guard nhưng claim exact parity
related=0 nhưng claim relation latency PASS
configured concurrency bị claim là actual concurrency
raw relation/table input từ user/environment
production query đổi nhưng search_code/search_api không chạy
```

### Should fix

```text
plan output không deterministic
không ghi DB/runtime version
không phân biệt representative và exact plan
không ghi fixture relation status
không ghi errors/timeouts
```

## 13. Acceptance decision

Revision 4 chỉ được đóng khi:

```text
fresh default benchmark PASS;
fresh bounded benchmark PASS;
EXPLAIN errors fail loudly;
sáu plan labels có output hoặc blocker cụ thể;
project scope và bounded limit được xác minh;
report không còn status mâu thuẫn;
relation fixture limitation được ghi đúng;
search_code và search_api không regression;
cursor/cache/MCP giữ đúng DEFERRED/NOT OPENED;
```

Status hợp lệ:

```text
PASS — evidence plan đầy đủ, parity đủ, không cần optimization
PARTIAL — plan evidence có nhưng exact parity/fixture/methodology còn thiếu
BLOCKED — environment không tạo được evidence đáng tin cậy
```

Với report hiện tại, status an toàn trước fresh validation là:

```text
Seed query-plan: reported PASS bounded
Relation query-plan: reported PASS bounded nhưng cần verify
Exact production query parity: NOT VERIFIED
Relation latency: NOT VERIFIED vì related=0
Overall last phase: OPEN
```

## 14. Handoff implementation

Agent thực hiện theo thứ tự:

```text
1. đọc report và diff hiện tại của tests/search_benchmark.rs;
2. chạy baseline default và bounded benchmark;
3. kiểm tra EXPLAIN output và error handling;
4. đối chiếu sáu query shapes với production repository;
5. tạo relation fixture thật hoặc ghi blocker;
6. không claim actual concurrency nếu code vẫn tuần tự;
7. cập nhật report consistency;
8. chạy search_code/search_api/full validation;
9. chỉ mở optimization khi đủ measured gate;
10. giữ cursor/cache/MCP deferred/not opened.
```

Kết luận handoff:

```text
Revision 4: READY FOR IMPLEMENTATION
MVP CLI/HTTP: PASS theo targeted evidence
Benchmark: PASS bounded theo report hiện tại
Query-plan: cần fresh verification và report reconciliation
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
