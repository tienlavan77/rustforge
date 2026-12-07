# Code Search — Last Phase Revision 14
## Hướng dẫn xử lý các phần giới hạn còn lại

> Ngày: 2026-12-07
>
> Báo cáo tổng hợp: `docs/search-code/last-phase/report.md`
>
> Benchmark: `docs/search-code/last-phase/benchmark-report.md`
>
> Query plan: `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-13.md`
>
> Trạng thái: LIMITATIONS WORKSTREAM — xử lý từng giới hạn bằng gate riêng, không hạ chuẩn evidence.

## 1. Các giới hạn hiện tại

Bounded code-search implementation đã đủ evidence để nghiệm thu trong bounded scope. Các giới hạn còn lại là:

```text
1. Full cargo test --all-targets còn PARTIAL do mcp_http_isolation và skills_api failures.
2. Remote CI exact SHA chưa được xác minh.
3. Controlled cold database chưa có.
4. Production SLO/scale chưa được chứng minh.
5. Cursor chưa mở.
6. Cache chưa mở.
7. FULLTEXT/projection/index optimization chưa mở.
8. MCP code-search chưa mở.
```

Không xử lý tất cả bằng cách đổi status. Mỗi giới hạn phải có một trong ba kết quả:

```text
IMPLEMENTED + VERIFIED
DEFERRED với gate rõ ràng
BLOCKED với nguyên nhân và owner/action rõ ràng
```

## 2. Thứ tự ưu tiên

Coder/maintainer thực hiện theo thứ tự:

```text
P0. Reproduce và phân loại full-suite failures.
P1. Chạy remote CI đúng commit SHA nếu có quyền và pipeline.
P2. Xác định có requirement production SLO/scale hay không.
P3. Chỉ khi có SLO mới mở cold/scale benchmark.
P4. Chỉ khi có product requirement mới mở cursor/cache/MCP.
P5. Chỉ khi có measured bottleneck mới mở FULLTEXT/projection/index optimization.
```

Không bắt đầu bằng cursor, cache hoặc index optimization chỉ vì report còn ghi `DEFERRED`.

## 3. P0 — Xử lý full test suite failures

### 3.1. Reproduce riêng hai failure

Chạy độc lập để tránh log bị lẫn:

```bash
cargo test --test mcp_http_isolation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test skills_api --no-fail-fast -- --nocapture --test-threads=1
```

Sau đó ghi lại:

```text
exact command
exit code
failed test names
first relevant error
whether failure is deterministic
whether failure touches code-search files
```

Không gọi chúng là `unrelated pre-existing` chỉ dựa vào tên test; phải kiểm tra failure stack và diff hiện tại.

### 3.2. Phân loại

Mỗi failure phải được phân loại một trong các nhóm:

```text
code regression caused by current branch
fixture/environment failure
database/service prerequisite missing
pre-existing failure confirmed by comparison with base SHA
```

Nếu là code regression:

```text
sửa production/test code
chạy lại targeted test
chạy lại full suite
```

Nếu là fixture/environment failure:

```text
ghi prerequisite cụ thể
không sửa code-search để che failure
đánh dấu BLOCKED hoặc NOT RUN vì environment
```

Nếu là pre-existing failure:

```text
chứng minh bằng base commit hoặc known CI result
ghi rõ evidence source
không claim full suite PASS
```

### 3.3. Acceptance

Chỉ nâng `Full all-targets` thành `PASS` khi:

```text
cargo test --all-targets --no-fail-fast -- --test-threads=1
đã chạy đến exit
0 failed
0 ignored nếu report yêu cầu không có ignored
0 blocked
```

Nếu không đạt, giữ:

```text
Full all-targets: PARTIAL/BLOCKED
```

## 4. P1 — Remote CI exact SHA

### 4.1. Điều kiện cần

Remote CI chỉ được claim khi:

```text
commit SHA local được ghi lại
CI chạy đúng commit SHA đó
workflow/job hoàn tất
artifact/log có thể đối chiếu
search_code/search_api/search_benchmark kết quả phù hợp
```

Không dùng một CI run ở SHA khác để claim cho branch hiện tại.

### 4.2. Quy trình

```bash
git rev-parse HEAD
git status --short
```

Nếu working tree còn thay đổi production code, phải commit theo workflow được ủy quyền trước khi đối chiếu remote SHA. Không tự commit/push nếu chưa được yêu cầu.

Sau khi CI chạy, ghi:

```text
remote provider/workflow
exact SHA
job names
passed/failed/ignored
artifact link hoặc run identifier
```

Nếu không có quyền hoặc CI chưa chạy:

```text
Remote CI exact SHA: NOT VERIFIED
```

Không thay bằng local test.

## 5. P2/P3 — Cold database và scale benchmark

### 5.1. Không gọi process restart là database cold

Controlled cold database chỉ được claim nếu có kiểm soát rõ:

```text
MariaDB instance/buffer pool boundary
fixture size/distribution
database restart or buffer-pool reset method
warm-up samples excluded
cold sample definition
permissions and cleanup
```

Nếu chỉ tạo pool mới hoặc restart process test:

```text
process/pool cold only
không claim database cold
```

Không restart hoặc kill database/process không thuộc fixture khi chưa được ủy quyền.

### 5.2. Mở scale benchmark chỉ khi có requirement

Cần ghi product/SLO input trước:

```text
target p95/p99
expected files/symbols/project size
expected requests per second
concurrency target
acceptable error/timeout rate
```

Benchmark scale phải giữ:

```text
project isolation
relation fixture correctness
bounded concurrency
per-request timeout
errors/timeouts/join errors
result correctness
```

Không dùng local debug benchmark nhỏ để claim production capacity.

### 5.3. Output bắt buộc

```text
fixture size/distribution
MariaDB/runtime/build
mode sequential/concurrent
configured concurrency
actual_in_flight_max
samples
warm-up count
p50/p95/p99
errors/timeouts/join_errors
result/related counts
```

Nếu không có SLO hoặc controlled environment, giữ:

```text
Production SLO: NOT CLAIMED
Scale evidence: DEFERRED
Cold database: NOT AVAILABLE
```

## 6. Cursor gate

Không triển khai cursor chỉ để xóa dòng `DEFERRED`. Chỉ mở khi:

```text
product yêu cầu pagination
hoặc top-N bounded contract được chứng minh là không đủ
```

Nếu gate mở, cursor phải nằm trong shared domain, không chỉ ở HTTP handler. Payload phải bind tối thiểu:

```text
project_id
normalized query và tất cả filters
limit/relation options
authorization scope nếu có
stable sort position
index/graph/resolver revisions
schema/version/integrity
```

Acceptance tests bắt buộc:

```text
page 1/page 2 không duplicate hoặc missing
ordering deterministic
tampered cursor bị reject
cursor khác project/query/filter bị reject
revision mismatch đúng contract
CLI/HTTP parity
size/decode bounded
```

Nếu chưa có requirement:

```text
Cursor: DEFERRED / NOT OPENED
```

## 7. Cache gate

Chỉ mở cache khi có:

```text
measured bottleneck
latency/throughput SLO
explicit product requirement
```

Nếu mở, cache phải nằm dưới shared search domain:

```text
CLI/HTTP -> shared search domain -> cache/repository
```

Cache key phải bind:

```text
project_id
normalized query
language/path/kind
limit/related/include options
authorization scope
index/graph/resolver revision
cache schema version
```

Acceptance tests:

```text
project A không nhận cache project B
filter/limit khác tạo miss
revision đổi tạo miss
permission scope đổi tạo miss
TTL/size bound
stale/deleted relation không trở thành current
CLI/HTTP parity
```

Không thêm distributed cache dependency để thử nghiệm.

Nếu chưa có gate:

```text
Cache: DEFERRED / NOT OPENED
```

## 8. FULLTEXT/projection/index optimization gate

Không sửa SQL/index/schema dựa trên một EXPLAIN hoặc một latency sample.

Cần đủ:

```text
representative workload
measured bottleneck hoặc SLO degradation
before query plan
before correctness evidence
proposed change
after query plan
after correctness evidence
before/after latency comparison
```

Mọi thay đổi phải giữ:

```text
project_id scope
publication/index/graph/resolver guards
checksum/stale behavior
relation allowlist
CLI/HTTP parity
```

Nếu chưa đủ:

```text
FULLTEXT/projection/index optimization: DEFERRED
```

## 9. MCP code-search gate

Không tạo fake MCP tool hoặc dependency chỉ để hoàn thiện checklist.

Chỉ mở khi được phê duyệt requirement về:

```text
MCP SDK/transport
authentication mapping
project/session binding
request/response serialization
error mapping
parity harness
remote CI setup
```

Kiến trúc bắt buộc:

```text
MCP code_search
  -> SearchRequest
  -> shared code_search::search
  -> SearchResponse
```

MCP adapter không được có:

```text
SQL riêng
ranking riêng
filesystem scan
index mutation
project override
arbitrary handler execution
```

MCP HTTP/Streamable HTTP tiếp tục ngoài phạm vi nếu chưa có application-server requirement.

## 10. Cập nhật reports

`report.md` là source of truth. Mỗi giới hạn phải có status và blocker/next action riêng:

```text
Full all-targets: PASS/PARTIAL/BLOCKED
Remote CI exact SHA: VERIFIED/NOT VERIFIED
Cold database: VERIFIED/NOT AVAILABLE
Production SLO: CLAIMED only with accepted evidence, otherwise NOT CLAIMED
Cursor: IMPLEMENTED/DEFERRED/BLOCKED
Cache: IMPLEMENTED/DEFERRED/BLOCKED
FULLTEXT/projection: IMPLEMENTED/DEFERRED/BLOCKED
MCP code-search: IMPLEMENTED/DEFERRED/OUT OF SCOPE/BLOCKED
```

Không dùng các từ `PASS` mơ hồ cho capability chưa chạy. Không xóa historical evidence; gắn nhãn superseded khi cần.

## 11. Acceptance criteria Revision 14

```text
1. Hai full-suite failures đã được reproduce và phân loại.
2. Không có code-search regression bị bỏ sót.
3. Remote CI exact SHA được verify hoặc giữ NOT VERIFIED trung thực.
4. Cold database được verify bằng controlled boundary hoặc giữ NOT AVAILABLE.
5. Production SLO chỉ được claim khi có workload/SLO evidence được chấp nhận.
6. Cursor/cache/FULLTEXT/MCP chỉ mở khi gate tương ứng tồn tại.
7. Mọi capability deferred có lý do và next action.
8. report.md, benchmark-report.md và query-plan-report.md không mâu thuẫn.
9. Không claim Phase 4 full PASS từ bounded evidence.
10. Không tự commit/push hoặc sửa environment production để làm pass.
```

## 12. Handoff

```text
1. Reproduce mcp_http_isolation và skills_api riêng.
2. Phân loại regression hay environment/pre-existing.
3. Xác minh remote exact SHA nếu workflow có sẵn.
4. Chỉ mở cold/scale benchmark nếu product cung cấp SLO.
5. Giữ cursor/cache/FULLTEXT/MCP deferred nếu chưa có gate.
6. Cập nhật report theo từng limitation.
7. Bàn giao maintainer/product owner quyết định closure.
```

Kết luận:

```text
Revision 14: LIMITATIONS WORKSTREAM
Bounded code-search evidence đã đủ
Các giới hạn phải được xử lý bằng evidence hoặc gate riêng
Không đổi status chỉ để làm report đẹp
Không claim production SLO hoặc Phase 4 full PASS
```
