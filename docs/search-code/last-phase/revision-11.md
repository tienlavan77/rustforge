# Code Search — Last Phase Revision 11
## Hướng dẫn coder sửa code và đồng bộ evidence sau fresh report

> Ngày: 2026-12-07
>
> Đã đọc:
>
> - `docs/search-code/last-phase/report.md`
> - `docs/search-code/last-phase/benchmark-report.md`
> - `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-10.md`
>
> Trạng thái: IMPLEMENTATION/REPORT CONSISTENCY TASK — không điều tra lặp lại, không sửa report giả PASS.

## 1. Kết luận từ ba report

Fresh evidence trong hai report chuyên biệt hiện ghi nhận:

```text
shared relation query builder: PASS bounded
relation fixture: production parser/index/reconciliation path
relation_rows=1
related=1
actual bounded concurrency: đã đo bằng actual_in_flight_max
errors=0
timeouts=0
join_errors=0
search_code: 16 passed
search_api: 5 passed
cargo check --all-targets: PASS
```

Tuy nhiên `report.md` còn nhiều đoạn historical/status cũ mâu thuẫn với evidence mới:

```text
Benchmark methodology: PASS bounded nhưng dòng khác vẫn ghi actual concurrent execution chưa triển khai
Exact production parity: PASS ở phần kết luận nhưng NOT VERIFIED ở acceptance/final cũ
Relation latency: PASS bounded nhưng dòng cũ vẫn ghi related=0/unavailable
Actual concurrent execution: PASS ở Revision 6 nhưng NOT IMPLEMENTED ở acceptance/final cũ
Full all-targets: không được claim PASS vì có mcp_http_isolation và skills_api failures
```

Coder phải sửa code nếu validation phát hiện regression; sau đó phải dọn consistency của report. Không được tiếp tục tạo thêm SQL/fixture/concurrency implementation nếu fresh code đã đáp ứng các điều kiện trên.

## 2. Việc code bắt buộc — chỉ sửa nếu kiểm tra hiện tại chưa đủ

### 2.1. Benchmark relation fixture

Đối chiếu `tests/search_benchmark.rs` với evidence:

```text
relation fixture phải được tạo bởi parser/index/reconciliation
relation_rows phải được đếm từ database/search response thật
related case phải có related=1 hoặc lớn hơn
```

Nếu code hiện tại đã có `relation_rows=1` và assertion related row, giữ nguyên. Nếu chưa có, sửa theo đường production:

```rust
parse_scanned_file(...)
replace_file(...)
reconcile_project(...)
search(... include_related=true ...)
```

Không insert trực tiếp vào relation tables. Không cập nhật report thành PASS nếu benchmark vẫn trả `related=0`.

### 2.2. Shared production/EXPLAIN query shape

Đối chiếu:

```text
src/modules/code_index/search_repository.rs::fetch_related
tests/search_benchmark.rs
```

Điều kiện code phải giữ:

```text
production fetch_related dùng shared allowlisted builder
benchmark EXPLAIN dùng đúng builder đó
không còn relation SQL copy độc lập trong benchmark
relation table chỉ đến từ fixed enum/match
project_id/source_path/limit dùng bind
publication/index/graph/resolver/checksum guards không bị bỏ
```

Nếu đã đạt và `query-plan-report.md` ghi `PASS bounded`, không refactor lại chỉ để đổi tên type. Nếu chưa đạt, sửa code trước khi sửa status.

### 2.3. Bounded concurrency và accounting

Giữ implementation hiện tại nếu các điều kiện sau được chứng minh:

```text
Semaphore giới hạn task
actual_in_flight_max đo bằng counter thật
InFlightGuard giảm counter trên success/error/timeout
errors/timeouts/join_errors là counter thật
failed task không được đưa vào latency samples
actual_in_flight_max <= configured_concurrency
```

Chỉ sửa nếu code vẫn dùng `expect` để biến request/join failure thành panic hoặc in counter giả. Không tạo load test mới và không tăng bound ngoài `1..=16`.

## 3. Việc quan trọng nhất — sửa `report.md` cho nhất quán

Sau khi xác nhận fresh output, cập nhật các status cũ trong `report.md` theo ma trận sau:

| Nội dung | Status phải dùng |
|---|---|
| Benchmark execution | `PASS bounded` |
| Benchmark methodology | `PASS bounded` hoặc `PARTIAL` nếu còn thiếu cold/remote evidence |
| Configured concurrency | `PASS bounded` |
| Actual concurrent execution | `PASS bounded — measured actual_in_flight_max` |
| Query-plan shape evidence | `PASS bounded` |
| Exact production `fetch_related` SQL parity | `PASS bounded — shared allowlisted builder` |
| Relation fixture correctness | `PASS bounded — production parser/index/reconciliation` |
| Relation latency | `PASS bounded — relation_rows=1, related=1` |
| FULLTEXT/projection | `DEFERRED` |
| Cursor | `DEFERRED / NOT OPENED` |
| Cache | `DEFERRED / NOT OPENED` |
| MCP code-search | `NOT OPENED / OUT OF SCOPE` |
| Remote CI exact SHA | `NOT VERIFIED` |
| Full last-phase closure | `OPEN` nếu chưa có acceptance decision |

Phải sửa toàn bộ occurrences mâu thuẫn, không chỉ phần đầu report. Cụ thể tìm và xử lý các câu cũ:

```text
actual concurrent execution is not implemented
actual concurrent execution chưa triển khai
benchmark loop remains sequential
Exact production parity: NOT VERIFIED
EXPLAIN uses representative shapes only
relation rows unavailable
related=0
relation latency: NOT VERIFIED
```

Các câu trên chỉ được giữ trong historical section nếu ghi rõ đó là trạng thái trước Revision 10; không được để trong acceptance matrix/final status như trạng thái hiện tại.

## 4. Không được rewrite historical evidence sai cách

Không xóa lịch sử Revision 6–10. Nếu giữ historical section, thêm nhãn:

```text
Historical status before Revision 10 fresh evidence
```

hoặc:

```text
Superseded by Revision 10 fresh evidence
```

Không được biến test cũ thành evidence mới. Fresh evidence hiện tại phải ghi rõ ngày, command và kết quả.

## 5. Sửa các mâu thuẫn cụ thể trong report

### 5.1. Benchmark methodology

Nếu concurrency runner đã pass, sửa các dòng hiện tại đang nói:

```text
Benchmark methodology: PASS bounded — actual concurrent execution chưa triển khai
```

thành:

```text
Benchmark methodology: PASS bounded — actual concurrent execution measured; cold database and remote CI remain unavailable
```

### 5.2. Relation evidence

Nếu fresh benchmark ghi:

```text
relation_rows=1
related=1
```

thì không được giữ các dòng hiện tại nói:

```text
relation rows unavailable
related=0
no relation latency claim
```

Các dòng đó chỉ được giữ ở historical subsection có nhãn rõ ràng.

### 5.3. Exact parity

Nếu query-plan report đã ghi:

```text
EXPLAIN prepends EXPLAIN to the shared allowlisted builder
```

thì acceptance matrix và final status của `report.md` phải là:

```text
Exact production query parity: PASS bounded
```

Không claim production SLO; đây chỉ là parity/query-shape evidence bounded.

### 5.4. Full validation

`report.md` phải tiếp tục ghi trung thực:

```text
Targeted search suites: PASS
cargo check --all-targets: PASS
full cargo test --all-targets: NOT PASS / PARTIAL
blockers: mcp_http_isolation and skills_api unrelated pre-existing failures
```

Không được ghi toàn bộ Phase 4 hoặc toàn bộ test suite là PASS.

## 6. Chạy validation tối thiểu

Nếu có code change, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu chỉ sửa documentation sau khi code đã được validate, không được ghi đó là fresh code test. Ghi riêng:

```text
code changed: yes/no
fresh targeted tests: result
full all-targets: result and known unrelated failures
remote CI exact SHA: not run/not verified
```

## 7. Acceptance criteria Revision 11

Revision 11 hoàn tất khi:

```text
1. code vẫn chứng minh shared production/EXPLAIN query builder;
2. relation fixture vẫn dùng production path và relation_rows > 0;
3. actual concurrency/accounting không regression;
4. report.md không còn current-status contradiction;
5. benchmark-report.md và query-plan-report.md khớp report.md;
6. historical statuses được gắn nhãn, không bị trình bày như status hiện tại;
7. targeted search evidence giữ PASS;
8. full all-targets failures được ghi rõ, không claim PASS;
9. cursor/cache/MCP/FULLTEXT vẫn deferred/not opened;
10. không claim production SLO, remote CI hoặc Phase 4 full PASS.
```

## 8. Handoff ngắn cho coder

```text
1. Không tạo thêm revision điều tra.
2. Kiểm tra code hiện tại chỉ để phát hiện regression của relation fixture, shared builder hoặc counters.
3. Nếu không có regression, không sửa production code vô ích.
4. Dọn toàn bộ current status mâu thuẫn trong report.md.
5. Đánh dấu historical Revision 6–10 rõ ràng.
6. Đối chiếu benchmark-report.md và query-plan-report.md với report.md.
7. Chạy diff check và targeted validation khi có code change.
8. Giữ Last phase OPEN cho đến khi có acceptance decision chính thức.
```

Kết luận:

```text
Revision 11: FIX CODE ONLY IF NEEDED, THEN NORMALIZE REPORTS
Fresh bounded evidence: parity + relation fixture + concurrency PASS
Remaining release gates: cursor/cache/MCP deferred, remote CI not verified
No investigation-only loop
```
