# Code Search — Last Phase Revision 12
## Hướng dẫn hoàn tất code/report consistency và chuẩn bị closure

> Ngày: 2026-12-07
>
> Đã đọc:
>
> - `docs/search-code/last-phase/report.md`
> - `docs/search-code/last-phase/benchmark-report.md`
> - `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-11.md`
>
> Trạng thái: FINAL CONSISTENCY TASK — không mở thêm investigation nếu không có regression.

## 1. Evidence hiện tại

Ba báo cáo hiện ghi nhận các capability bounded sau đã hoàn tất:

```text
MVP CLI/HTTP: PASS targeted
Benchmark execution: PASS bounded
Shared production/EXPLAIN relation builder: PASS bounded
Query-plan seed + five relation shapes: PASS bounded
Production parser/index/reconciliation relation fixture: PASS bounded
relation_rows=1
related=1
Actual bounded concurrency measured by actual_in_flight_max
errors=0
timeouts=0
join_errors=0
search_code: 16 passed
search_api: 5 passed
cargo check --all-targets: PASS
```

Các giới hạn vẫn còn và phải giữ nguyên:

```text
controlled cold database: chưa có
remote CI exact SHA: chưa verified
production SLO: chưa claim
full cargo test --all-targets: PARTIAL do mcp_http_isolation và skills_api failures
cursor: DEFERRED
cache: DEFERRED
FULLTEXT/projection: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
```

## 2. Việc coder phải làm

### 2.1. Không sửa production code nếu không có regression

Không tạo thêm:

```text
query builder mới
relation fixture mới
concurrency runner mới
cursor
cache
MCP adapter
FULLTEXT/projection/index rewrite
```

Chỉ kiểm tra code hiện tại để bảo đảm các invariant sau không bị regression:

```text
project_id bind ở mọi repository query
relation allowlist cố định
production và EXPLAIN dùng chung relation builder
relation fixture đi qua parser/index/reconciliation
actual_in_flight_max được đo thật và không vượt semaphore bound
errors/timeouts/join_errors là counters thật
stale/checksum/publication/graph/resolver guards còn nguyên
```

Nếu các điều kiện trên đã pass, chỉ thực hiện report normalization và validation cần thiết.

### 2.2. Sửa mâu thuẫn còn lại trong `report.md`

Tìm toàn bộ các cụm cũ sau:

```text
actual concurrent execution chưa triển khai
actual concurrent execution is not implemented
benchmark loop remains sequential
relation rows unavailable
related=0
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
```

Không được để các câu này xuất hiện như current status trong phần kết luận, acceptance matrix hoặc final status. Nếu cần giữ, chỉ giữ trong historical section và gắn nhãn:

```text
Historical status before Revision 10/11
Superseded by fresh bounded evidence
```

Cụ thể, dòng hiện tại tương đương:

```text
Benchmark methodology: PASS bounded — actual concurrent execution chưa triển khai
```

phải được sửa thành:

```text
Benchmark methodology: PASS bounded — actual concurrent execution measured; cold database and remote CI remain unavailable
```

Các status current phải là:

```text
Actual concurrent execution: PASS bounded — measured actual_in_flight_max
Exact production fetch_related SQL parity: PASS bounded — shared allowlisted builder
Relation fixture correctness: PASS bounded — production parser/index/reconciliation
Relation latency: PASS bounded — relation_rows=1, related=1
```

### 2.3. Giữ đúng historical record

Không xóa các revision cũ. Không biến evidence cũ thành fresh evidence. Các section Revision 6–11 phải có nhãn rõ:

```text
Historical status / superseded by current evidence
```

Nếu một historical section chứa status cũ như `NOT VERIFIED`, phải ghi rõ đó là status tại thời điểm trước relation fixture/shared builder, không phải blocker hiện tại.

## 3. Đồng bộ ba báo cáo

Sau khi sửa consistency, đối chiếu các giá trị sau giữa:

```text
report.md
benchmark-report.md
query-plan-report.md
```

| Evidence | Giá trị current bắt buộc |
|---|---|
| Benchmark execution | `PASS bounded` |
| Benchmark methodology | `PASS bounded`, cold/remote limits retained |
| Actual concurrency | measured `actual_in_flight_max` |
| Relation fixture | production path, `relation_rows=1` |
| Related result | `related=1` trong relation case |
| Query-plan shapes | seed + imports/dependencies/calls/references/tests |
| Exact production parity | `PASS bounded`, shared allowlisted builder |
| Relation latency | `PASS bounded`, không phải production SLO |
| Remote CI exact SHA | `NOT VERIFIED` nếu chưa chạy |
| Full all-targets | `PARTIAL`, ghi rõ hai failure không liên quan |

Không để benchmark report nói một trạng thái còn report chính nói trạng thái ngược lại.

## 4. Fresh validation

Nếu chỉ sửa documentation:

```bash
git diff --check
```

Không ghi documentation-only change là fresh code validation.

Nếu coder sửa code, chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Kết quả phải ghi riêng:

```text
passed
failed
ignored
blocked/not-run
known unrelated failures
remote CI exact SHA
```

Không tính `ignored`, `blocked`, command chưa exit hoặc local benchmark nhỏ là production release evidence.

## 5. Acceptance criteria Revision 12

Revision 12 hoàn tất khi:

```text
1. report.md không còn current-status contradiction;
2. benchmark-report.md và query-plan-report.md khớp report.md;
3. bounded parity vẫn ghi PASS đúng phạm vi;
4. relation_rows/related evidence vẫn ghi đúng 1;
5. actual concurrency không bị ghi nhầm là chưa triển khai;
6. historical sections được gắn nhãn rõ và không bị dùng làm current status;
7. full all-targets failure không bị ghi thành PASS;
8. remote CI và production SLO không bị claim;
9. cursor/cache/MCP/FULLTEXT vẫn deferred/not opened;
10. last phase chỉ giữ OPEN cho release/acceptance decision còn thiếu, không phải vì report mâu thuẫn.
```

## 6. Closure boundary

Sau Revision 12, không tạo thêm revision điều tra cùng các evidence đã có. Chỉ mở task mới nếu có một trong các yêu cầu thực sự mới:

```text
product yêu cầu cursor
product yêu cầu cache
product yêu cầu MCP code-search
SLO/scale requirement cần workload mới
remote CI exact SHA cần được xác minh
production release cần acceptance decision
```

Nếu không có requirement mới, trạng thái hợp lệ là:

```text
Last phase: OPEN pending explicit acceptance/closure decision
Bounded implementation evidence: COMPLETE
Optional capabilities: DEFERRED / OUT OF SCOPE
```

Không đổi `Last phase` thành `CLOSED` chỉ bằng cách sửa văn bản nếu chưa có người/product owner chấp nhận closure.

## 7. Handoff cho coder

```text
1. Không điều tra lại relation, query plan hoặc concurrency.
2. Kiểm tra regression tối thiểu; chỉ sửa code nếu invariant bị hỏng.
3. Dọn toàn bộ current status cũ trong report.md.
4. Giữ historical Revision 6–11 nhưng gắn nhãn superseded.
5. Đối chiếu ba report theo bảng Section 3.
6. Chạy git diff --check; nếu code đổi thì chạy validation matrix.
7. Ghi rõ full all-targets partial và remote CI not verified.
8. Bàn giao cho acceptance decision, không tạo thêm report-only revision.
```

Kết luận:

```text
Revision 12: FINALIZE CONSISTENCY, THEN STOP INVESTIGATING
Bounded code-search evidence: PASS
Current remaining gate: explicit acceptance/closure decision
No speculative implementation
No Phase 4 full PASS or production SLO claim
```
