# Code Search — Last Phase Revision 3
## Hướng dẫn chỉnh sửa code theo report hiện tại

> Ngày: 2026-12-06
>
> Report nguồn: `docs/search-code/last-phase/report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-2.md`
>
> Phạm vi: sửa consistency của report và làm query-plan evidence phản ánh đúng query production.
>
> Trạng thái: IMPLEMENTATION GUIDANCE — chưa phải report nghiệm thu.

## 1. Finding từ report hiện tại

Report đang có hai nhóm trạng thái mâu thuẫn:

Ở phần kết luận ghi:

```text
Benchmark baseline: PASS bounded
Query-plan evidence: PASS bounded for seed and five relation query shapes
```

Nhưng ở phần chi tiết và acceptance matrix vẫn ghi:

```text
EXPLAIN evidence: NOT IMPLEMENTED
EXPLAIN relation query evidence: NOT IMPLEMENTED
Query-plan/EXPLAIN evidence: NOT IMPLEMENTED
```

Phải sửa report để chỉ có một trạng thái được phân loại rõ:

```text
seed query-plan: PASS bounded
relation query-plan: PASS bounded hoặc PARTIAL/BLOCKED
overall query-plan workstream: PASS/PARTIAL/BLOCKED
```

Không được vừa ghi PASS vừa ghi NOT IMPLEMENTED cho cùng một evidence.

## 2. Finding từ implementation hiện tại

`tests/search_benchmark.rs` hiện đã có:

```text
seed EXPLAIN
related_imports EXPLAIN
related_dependencies EXPLAIN
related_calls EXPLAIN
related_references EXPLAIN
related_tests EXPLAIN
```

Tuy nhiên cần xử lý các vấn đề sau trước khi coi evidence là production-representative:

```text
relation EXPLAIN query đang là query rút gọn;
chưa phản ánh đầy đủ join/status/publication/checksum predicates của fetch_related;
fetch lỗi đang dùng unwrap_or_default(), có thể biến lỗi query-plan thành output rỗng;
query-plan không assert có row/plan hợp lệ;
related fixture rows vẫn unavailable nên chưa đo được relation result latency;
concurrency chỉ được parse/clamp/in ra, chưa chắc đã thực sự chạy concurrent requests.
```

## 3. Mục tiêu Revision 3

Revision 3 chỉ làm các việc sau:

```text
1. làm query-plan helper fail loudly khi EXPLAIN lỗi;
2. bảo đảm query shape dùng để EXPLAIN tương ứng với production repository query;
3. giữ project scope và bounded LIMIT trong mọi EXPLAIN;
4. phân biệt plan evidence với actual relation-result evidence;
5. cập nhật report nhất quán với command output mới;
6. không mở cursor/cache/MCP/optimization nếu chưa có gate riêng.
```

Không được dùng Revision 3 để tạo PASS giả cho relation performance khi fixture không có relation rows.

## 4. File boundary

Ưu tiên chỉnh:

```text
tests/search_benchmark.rs
docs/search-code/last-phase/report.md
docs/search-code/last-phase/revision-3.md
```

Chỉ chỉnh production repository nếu cần tách query shape dùng chung để tránh benchmark drift:

```text
src/modules/code_index/search_repository.rs
```

Không thêm SQL vào:

```text
src/cli/commands/project.rs
src/modules/projects/search_handler.rs
```

Không thay đổi ranking, validation hoặc relation semantics chỉ để phục vụ benchmark.

## 5. Sửa error handling của EXPLAIN

### 5.1. Không nuốt lỗi

Thay các pattern tương đương:

```rust
.fetch_all(&pool)
.await
.unwrap_or_default();
```

bằng behavior làm test fail rõ ràng khi EXPLAIN không chạy được:

```text
await lỗi -> test fail với context của query shape
```

Có thể dùng `expect` có label hoặc map lỗi rõ ràng, ví dụ context phải nêu:

```text
shape=seed_file_access
shape=related_imports
shape=related_dependencies
shape=related_calls
shape=related_references
shape=related_tests
```

Không được chuyển lỗi database/query-plan thành:

```text
summary=[]
PASS
```

### 5.2. Assert plan output

Mỗi EXPLAIN phải kiểm tra tối thiểu:

```text
rows không rỗng
có table/access type hợp lệ
label shape đúng
```

Nếu MariaDB trả `key = NULL`, đó là evidence về việc không dùng index, không phải lỗi test. Phải ghi lại giá trị null thay vì tự biến thành pass/fail không giải thích.

Nếu query shape không trả plan vì schema/DB version không hỗ trợ, test phải fail hoặc trả BLOCKED rõ ràng; không dùng empty default.

## 6. Làm query-plan khớp production query

### 6.1. Seed search

Seed plan phải phản ánh query retrieval thực tế, không chỉ query minh họa:

```text
code_index_files
LEFT JOIN code_index_symbols
project_id predicate
language/path/kind predicates nếu case đang đo
LIMIT bound
```

Nếu chưa thể EXPLAIN đúng dynamic query shape, ghi rõ:

```text
seed plan là representative shape, không phải exact generated SQL
```

Không claim exact plan parity nếu query benchmark khác production query.

### 6.2. Related queries

`fetch_related` có các relation-specific table, join và guards khác nhau. EXPLAIN phải phản ánh ít nhất các phần có ảnh hưởng đến access plan:

```text
project_id
source file join
source path predicate
relation table
current/publication status predicate khi include_non_resolved=false
bounded LIMIT
```

Các relation bắt buộc:

```text
imports
dependencies
calls
references
tests
```

Đặc biệt `tests` có semantics khác các relation còn lại. Không dùng cùng một query shape generic rồi gắn nhãn `related_tests`.

### 6.3. Không duplicate SQL contract nếu có thể tránh

Nếu production query được xây dựng bằng format động trong `fetch_related`, có thể:

```text
extract query-shape builder nội bộ, có allowlisted relation enum;
production fetch và test EXPLAIN dùng cùng builder;
parameters vẫn bind riêng;
```

Không cho test truyền raw relation/table name từ environment hoặc user input.

Nếu không tách builder, phải document rõ EXPLAIN là representative shape và kiểm tra thủ công rằng predicate quan trọng không bị bỏ.

## 7. Project scope và safety invariants

Mọi EXPLAIN query phải:

```text
bind project_id
bind source_path hoặc fixture path
bind bounded LIMIT
chỉ dùng relation/table allowlist compile-time
không nhận raw SQL từ user/environment
không mutate database
không đọc source bytes
```

Không log:

```text
DATABASE_URL
password/token/Authorization header
raw source content
private filesystem path ngoài evidence cần thiết
```

EXPLAIN là read-only diagnostic evidence; không dùng nó để bypass authorization hoặc project isolation.

## 8. Relation fixture và evidence classification

Cần phân biệt ba mức evidence:

```text
A. query-plan shape evidence
   EXPLAIN chạy thành công và trả access metadata.

B. relation query correctness evidence
   fixture có relation row, search trả đúng relation/status/scope.

C. relation latency evidence
   benchmark đo query có related rows thực tế.
```

Hiện report có thể đạt A nếu cả sáu plan chạy thành công, nhưng không được tự suy ra B/C khi:

```text
related=0
relation fixture rows unavailable
```

Nếu chưa seed relation fixture hợp lệ:

```text
query-plan: PASS bounded
relation correctness: giữ theo search_code tests hiện có
relation latency: NOT VERIFIED / BLOCKED
```

Không mutate production relation rows để tạo benchmark data.

## 9. Concurrency status phải trung thực

`SEARCH_BENCHMARK_CONCURRENCY` hiện có thể được parse và clamp. Trước khi report concurrency evidence:

```text
xác nhận benchmark thực sự chạy bounded concurrent requests;
Semaphore/Tokio task count không vượt configured bound;
đếm errors/timeouts riêng;
assert project scope/correctness cho response;
```

Nếu code chỉ in configuration mà vẫn chạy vòng lặp tuần tự:

```text
concurrency configured: PASS bounded
concurrent execution: NOT IMPLEMENTED
```

Không ghi `concurrent benchmark PASS` trong trường hợp này.

## 10. Report consistency update

Sau khi code/test chạy, cập nhật `report.md` theo cấu trúc duy nhất:

```text
Benchmark baseline: PASS bounded
Benchmark methodology: PASS/PARTIAL
Seed query-plan: PASS bounded
Relation query-plan: PASS bounded/PARTIAL/BLOCKED
Relation fixture correctness: PASS theo search_code hoặc NOT VERIFIED
Relation latency: NOT VERIFIED/BLOCKED nếu related rows unavailable
Overall query-plan workstream: PASS/PARTIAL/BLOCKED
```

Xóa hoặc thay các dòng cũ mâu thuẫn:

```text
EXPLAIN evidence: NOT IMPLEMENTED
```

nếu seed/related plan đã thực sự chạy PASS.

Nếu chỉ có representative plan chứ chưa exact production query plan, ghi rõ:

```text
Representative query-plan evidence: PASS bounded
Exact production query-plan parity: NOT VERIFIED
```

Không ghi:

```text
Production scale PASS
Phase 4 full PASS
Production SLO PASS
```

## 11. Validation commands

Chạy fresh sau mọi thay đổi:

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

Nếu production code hoặc shared repository query thay đổi:

```text
chạy remote CI;
đối chiếu exact head SHA;
chỉ claim release evidence sau khi SHA match.
```

Không tính ignored, blocked, failed hoặc command chưa exit là PASS.

## 12. Cursor, cache và MCP

Giữ nguyên status hiện tại:

```text
Cursor: NOT OPENED / DEFERRED
Cache: NOT OPENED / DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

Không tạo fake MCP tool. Không thêm cursor/cache field speculative. Không thêm FULLTEXT/projection/index chỉ vì EXPLAIN output có `rows` lớn; cần measured bottleneck và before/after correctness.

## 13. Review gates

### Must fix

```text
unwrap_or_default() che lỗi EXPLAIN/query-plan
query-plan label relation không khớp query thực tế
relation EXPLAIN bỏ project_id hoặc LIMIT
report vừa ghi query-plan PASS vừa ghi NOT IMPLEMENTED
claim relation latency khi related rows = 0
configured concurrency bị claim là actual concurrency
raw SQL/user relation name đi vào EXPLAIN helper
production query thay đổi không có regression evidence
```

### Should fix

```text
seed plan chỉ là representative nhưng report gọi exact parity
plan output không deterministic
thiếu DB/runtime version
không ghi rows/index/access type
không tách plan evidence khỏi correctness/latency evidence
```

## 14. Acceptance decision

Revision 3 chỉ được đóng khi:

```text
EXPLAIN errors không bị nuốt;
seed plan có output được kiểm tra;
năm relation plan có output hoặc blocker rõ ràng;
query shape giữ project_id và bounded LIMIT;
report không còn trạng thái mâu thuẫn;
related fixture limitation được phân loại đúng;
search_code và search_api không regression;
benchmark default/bounded chạy đến exit;
cursor/cache/MCP vẫn giữ status deferred/not opened nếu chưa có gate.
```

Các status hợp lệ:

```text
PASS — plan evidence đầy đủ và consistency đã sửa
PARTIAL — plan chạy nhưng exact parity hoặc relation fixture còn thiếu
BLOCKED — environment/schema không cho tạo evidence đáng tin cậy
```

Với trạng thái hiện tại, trước khi chạy fresh validation, không được claim closure:

```text
Seed query-plan: reported PASS bounded
Relation query-plan: reported PASS bounded nhưng cần verify fresh
Relation fixture correctness/latency: NOT VERIFIED vì rows unavailable
Overall last phase: OPEN
```

## 15. Handoff implementation

Agent thực hiện:

```text
1. đọc report và kiểm tra diff hiện tại của tests/search_benchmark.rs;
2. sửa EXPLAIN error handling để không dùng empty default;
3. chạy seed và relation plan, lưu output an toàn;
4. xác minh relation query shape với fetch_related;
5. chạy default và bounded benchmark;
6. chạy search_code/search_api regression;
7. cập nhật toàn bộ report consistency;
8. chỉ mở production optimization nếu đủ measured gate;
9. giữ cursor/cache/MCP deferred/not opened;
10. chạy full validation và remote CI exact SHA nếu production code thay đổi.
```

Kết luận handoff:

```text
Revision 3: READY FOR IMPLEMENTATION
MVP CLI/HTTP: PASS theo targeted evidence
Benchmark: PASS bounded theo report hiện tại
Seed/relation query-plan: cần fresh verify và error handling hardening
Relation fixture latency: NOT VERIFIED
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED
Overall last phase: OPEN
```
