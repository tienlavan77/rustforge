# Code Search — Last Phase Revision 13
## Final coder handoff và acceptance gate

> Ngày: 2026-12-07
>
> Báo cáo tổng hợp: `docs/search-code/last-phase/report.md`
>
> Benchmark: `docs/search-code/last-phase/benchmark-report.md`
>
> Query plan: `docs/search-code/last-phase/query-plan-report.md`
>
> Revision trước: `docs/search-code/last-phase/revision-12.md`
>
> Trạng thái: FINAL HANDOFF — không tạo thêm vòng điều tra lặp lại.

## 1. Kết luận sau cùng từ evidence hiện có

Các hạng mục code-search bounded đã có evidence phù hợp:

```text
shared CLI/HTTP search domain: PASS
project isolation and relation guards: PASS theo targeted tests
benchmark execution: PASS bounded
actual bounded concurrency: PASS — actual_in_flight_max measured
relation fixture: PASS bounded — production parser/index/reconciliation path
relation result: PASS bounded — relation_rows=1, related=1
production/EXPLAIN query parity: PASS bounded — shared allowlisted builder
query-plan shapes: PASS bounded — seed + five relation shapes
search_code: 16 passed
search_api: 5 passed
cargo check --all-targets: PASS
```

Các giới hạn không được nâng status:

```text
production SLO: NOT CLAIMED
controlled cold database: NOT AVAILABLE
remote CI exact SHA: NOT VERIFIED
full cargo test --all-targets: PARTIAL do mcp_http_isolation và skills_api failures
cursor: DEFERRED
cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
FULLTEXT/projection: DEFERRED
```

## 2. Việc coder phải làm ngay

### 2.1. Không phát triển thêm capability

Không sửa thêm production search code nếu không có regression được tái hiện. Không thêm:

```text
cursor
cache
MCP adapter
MCP HTTP/Streamable HTTP
FULLTEXT/index/projection rewrite
semantic search
```

Không mở rộng benchmark ngoài bounded contract hiện tại.

### 2.2. Kiểm tra các invariant cuối

Chỉ cần rà soát và sửa nếu một invariant thực sự hỏng:

```text
mọi query repository giữ project_id
relation chỉ dùng allowlist cố định
EXPLAIN và fetch_related dùng shared builder
relation fixture không insert trực tiếp vào relation table
stale/checksum/publication/graph/resolver guards còn nguyên
actual_in_flight_max <= configured concurrency
error/timeout/join counters phản ánh kết quả thật
failed task không vào latency samples
cleanup chỉ xóa benchmark project
```

Nếu tất cả invariant còn đúng, không refactor code chỉ để tạo thêm diff.

## 3. Việc documentation cuối cùng

### 3.1. `report.md` là source of truth

Trong phần current status, acceptance matrix và final status, dùng các giá trị:

```text
Benchmark execution: PASS bounded
Benchmark methodology: PASS bounded — concurrent execution measured
Query-plan shape evidence: PASS bounded
Exact production fetch_related SQL parity: PASS bounded
Relation fixture correctness: PASS bounded
Relation latency: PASS bounded — relation_rows=1, related=1
Actual concurrent execution: PASS bounded
Remote CI exact SHA: NOT VERIFIED
Full all-targets: PARTIAL — unrelated mcp_http_isolation/skills_api failures
Cursor: DEFERRED
Cache: DEFERRED
MCP code-search: NOT OPENED / OUT OF SCOPE
FULLTEXT/projection: DEFERRED
Overall last phase: OPEN pending explicit acceptance decision
```

Không để current sections còn các câu:

```text
actual concurrent execution chưa triển khai
benchmark loop remains sequential
relation rows unavailable
related=0
Exact production parity: NOT VERIFIED
Relation latency: NOT VERIFIED
```

Nếu cần giữ những câu này, chuyển chúng vào historical section và ghi rõ:

```text
Historical status before Revision 10/11/12
Superseded by fresh bounded evidence
```

### 3.2. Đồng bộ báo cáo chuyên biệt

`benchmark-report.md` phải tiếp tục ghi:

```text
relation_rows=1
related=1
errors=0
timeouts=0
join_errors=0
actual_in_flight_max measured
```

`query-plan-report.md` phải tiếp tục ghi:

```text
five relation shapes captured
shared allowlisted builder
exact production parity: PASS bounded
```

Không thay các bounded PASS này thành production-scale PASS.

## 4. Validation cuối

### Nếu chỉ sửa documentation

Chạy:

```bash
git diff --check
```

Ghi rõ đây là documentation-only validation, không gọi đó là fresh code test.

### Nếu sửa code

Chạy đầy đủ:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Báo cáo riêng:

```text
passed
failed
ignored
blocked/not-run
known unrelated failures
remote CI exact SHA
```

Không che hoặc gộp các failure không liên quan thành PASS.

## 5. Acceptance decision template

Sau khi coder hoàn tất, product/maintainer có thể ghi decision riêng theo mẫu:

```text
Acceptance decision: BOUNDED CODE-SEARCH SCOPE ACCEPTED
Date: 2026-12-07

Accepted:
- shared CLI/HTTP search domain
- project-scoped retrieval and guards
- bounded benchmark execution
- measured bounded concurrency
- production-path relation fixture
- bounded relation latency evidence
- shared production/EXPLAIN query shape
- seed and five relation query-plan shapes

Not claimed:
- production SLO
- controlled cold-database performance
- remote CI exact-SHA evidence
- full repository test-suite PASS

Deferred:
- cursor pagination
- cache
- FULLTEXT/projection optimization
- MCP code-search
- MCP HTTP/Streamable HTTP
```

Chỉ khi có acceptance decision này mới được đổi `Overall last phase` từ `OPEN` sang `CLOSED` hoặc trạng thái release tương đương. Coder không tự quyết định closure bằng cách đổi text.

## 6. Acceptance criteria Revision 13

```text
1. Không còn current-status contradiction trong report.md.
2. benchmark-report.md và query-plan-report.md khớp source-of-truth.
3. Bounded parity, relation fixture, relation latency và concurrency được ghi đúng phạm vi.
4. Historical status được gắn nhãn, không bị dùng làm current evidence.
5. Full all-targets partial/failures được ghi trung thực.
6. Không claim production SLO, remote CI hoặc Phase 4 full PASS.
7. Không thêm capability speculative.
8. Validation phù hợp với loại thay đổi đã thực hiện.
9. Handoff chuyển sang maintainer/product acceptance.
10. Không tạo thêm revision điều tra nếu không có requirement hoặc regression mới.
```

## 7. Handoff cuối cho coder

```text
1. Kiểm tra regression, không viết lại implementation đã pass.
2. Dọn current status trong report.md.
3. Gắn nhãn historical cho các status cũ.
4. Đối chiếu benchmark-report.md và query-plan-report.md.
5. Chạy git diff --check; nếu code đổi thì chạy validation matrix.
6. Ghi rõ full all-targets partial và remote CI not verified.
7. Bàn giao acceptance decision cho maintainer/product owner.
8. Dừng tại đây, không tạo thêm report-only revision.
```

Kết luận:

```text
Revision 13: FINAL HANDOFF
Bounded code-search implementation evidence: COMPLETE
Remaining action: explicit acceptance/closure decision
No further investigation loop
```
