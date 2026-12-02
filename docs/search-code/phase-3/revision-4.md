# Revision 4 — Hướng dẫn đóng hoặc phân loại các deferred gates Phase 3

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-3-rp.md`, `docs/search-code/phase-3/revision-3.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 3: **AUTHENTICATED HTTP MVP và BOUNDED PRODUCT API PASS / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 3

Revision 3 đã đóng được các phần hardening có evidence:

```text
Admin authorization: PASS
Missing-token authentication: PASS
Cross-project isolation: PASS
Input boundary: PASS
CLI/HTTP parity: PASS
Structured observability MVP: PASS
Benchmark percentile baseline: PASS
FULLTEXT decision: DEFERRED đúng vì chưa có production bottleneck
```

Timeout đã được phân loại chính xác:

```text
Timeout wrapper: PASS implementation
Runtime timeout injection: DEFERRED
```

Các capability còn deferred:

```text
per-user project membership
metrics backend
cursor pagination
cache
production SLO benchmark/FULLTEXT
Tests relation semantics
Live graph revision
LLM/embedding
```

Trạng thái release:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

## 2. Mục tiêu Revision 4

R4 không mở rộng speculative feature. R4 phải biến từng deferred item thành:

```text
PASS có implementation/test/evidence
DEFERRED chính thức ngoài bounded MVP scope
BLOCKED vì thiếu requirement/dependency/security decision
```

Ưu tiên:

```text
P0: chốt product policy và security scope
P1: reliability/observability decision
P2: performance/product features khi có requirement
P3: Phase 2 dependency evidence
```

## 3. P0 — Chốt authorization policy

### 3.1. Current policy

Report đã xác nhận:

```text
Admin-scoped search: PASS
Per-user project membership: DEFERRED
```

Nếu product Phase 3 chỉ dành cho Admin, cần ghi chính thức:

```text
Phase 3 bounded API authorization = Admin-only
Per-user project authorization = ngoài scope
```

Không cần tạo membership model chỉ để làm test nếu product chưa yêu cầu.

### 3.2. Nếu product yêu cầu per-user scope

Phải triển khai đầy đủ:

```text
project membership model/table
role/permission mapping
middleware/service authorization check
cross-project negative test
include_non_resolved permission check
candidate snapshot isolation test
```

Không coi `project_id` từ path là authorization.

### 3.3. Acceptance

R4 report phải ghi rõ một trong:

```text
Admin-only policy: PASS, per-user scope DEFERRED by product policy
```

hoặc:

```text
Per-user membership: PASS, with runtime fixture and negative coverage
```

## 4. P0 — Timeout policy

R3 đã có wrapper 10 giây nhưng chưa có controlled slow DB injection.

### Option A — Giữ deferred

Được chấp nhận nếu bounded API chưa có requirement runtime timeout test cụ thể:

```text
Timeout wrapper: PASS implementation
Runtime timeout injection: DEFERRED
Reason: chưa có controlled slow database harness ổn định; tránh test flaky.
```

### Option B — Thêm controlled timeout test

Chỉ làm nếu harness có thể kiểm soát:

```text
DB/search operation delay có chủ đích
HTTP timeout error chuẩn hóa
request kết thúc bounded
không retry vô hạn
không mutate index
```

Không dùng sleep tùy tiện trong test để tuyên bố database timeout đã được nghiệm thu.

## 5. P1 — Metrics và observability

Structured logs hiện PASS MVP. Repository chưa có telemetry convention nên metrics backend có thể tiếp tục deferred.

Nếu implement metrics, trước hết xác định:

```text
metric library/convention của application
registry/lifecycle
bounded labels
export/scrape path
```

Metrics tối thiểu:

```text
code_search_requests_total
code_search_request_duration_ms
code_search_results_count
code_search_related_count
code_search_timeout_total
code_search_db_error_total
```

Labels phải bounded:

```text
status class
relation kind
language
result state
```

Không dùng raw query, source path tùy ý hoặc secret làm label.

Acceptance:

```text
Metrics backend: PASS nếu có convention + test/export evidence
Metrics backend: DEFERRED nếu application chưa có telemetry convention
Structured logs: PASS MVP trong cả hai trường hợp
```

## 6. P1 — Benchmark và FULLTEXT decision

R3 đã có fixture 20 files, 10 samples/case và p50/p95/p99. Đây là baseline hợp lệ, chưa phải production SLO.

### Chỉ benchmark thêm khi có SLO

Nếu product đưa latency target, cần đo:

```text
project nhỏ/vừa/lớn
concurrent requests
cold/warm database
include_related false/true
exact/alias/path/empty query
error/timeout rate
```

Ghi environment:

```text
MariaDB version
schema version
build profile
fixture size
pool size
CPU/RAM/container constraints
```

### FULLTEXT gate

Chỉ thêm projection khi:

```text
p95/p99 vượt SLO;
query plan/rows scanned chứng minh bottleneck;
checksum/index_version invalidation thiết kế xong;
upsert/delete/backfill/rollback có;
CLI/HTTP domain response không đổi.
```

Nếu chưa có SLO hoặc bottleneck:

```text
FULLTEXT: DEFERRED có chủ đích
```

## 7. P2 — Cursor pagination và cache

Không triển khai nếu bounded top-N đáp ứng bounded API.

### Cursor

Nếu có requirement:

```text
cursor bind project_id
query/filter fingerprint
sort tuple
index_version
graph_version
resolver_version
authorization scope
```

Test tampered cursor, cross-project cursor, filter mismatch và revision invalidation.

### Cache

Nếu có requirement/performance evidence:

```text
cache key gồm project/query/filters/relation/revisions/auth scope
invalidate khi index/graph/resolver/permission thay đổi
cache không bypass authorization
cache không trả stale như current
```

Nếu chưa có:

```text
Cursor: DEFERRED
Cache: DEFERRED
```

Đây là quyết định hợp lệ, không phải thiếu implementation bắt buộc.

## 8. P2 — Tests relation và live graph revision

### Tests relation

Tiếp tục deferred cho tới khi có:

```text
schema direction
authoritative resolution/publication semantics
RelatedResult mapping
checksum/version policy
```

Không đưa tests relation vào HTTP default exact related nếu chưa verified.

### Live graph revision

Chỉ PASS nếu có end-to-end:

```text
filesystem mutation
-> watcher enqueue
-> worker index
-> reconciliation publish
-> API search đọc revision mới
-> edge cũ không current
```

Nếu chỉ có repository/reconciliation mutation:

```text
repository stale mutation: PASS
live graph revision: DEFERRED
```

## 9. Regression gates

Giữ nguyên các test đã PASS:

```text
401 missing token
Admin non-role -> 403
cross-project isolation
CLI/HTTP domain parity
query/limit/relation/path boundary
empty result JSON
candidate project scope
publication/version guard
stale exact filtering
related deterministic ordering
benchmark baseline
```

Mọi thay đổi R4 không được làm HTTP và CLI domain response lệch nhau.

## 10. Acceptance matrix Revision 4

| Capability | Revision 3 | Điều kiện R4 |
|---|---|---|
| Authenticated HTTP search | PASS | Không regression |
| Admin authorization | PASS | Giữ 401/403 tests |
| Per-user project membership | DEFERRED | Product decision hoặc implementation đầy đủ |
| Cross-project isolation | PASS | Không regression |
| Input boundaries | PASS | Không regression |
| Timeout wrapper | PASS implementation | Giữ 10s bound |
| Runtime timeout injection | DEFERRED | Controlled test hoặc deferred reason |
| CLI/HTTP parity | PASS | Regression pass |
| Structured observability | PASS MVP | Không log secret |
| Metrics backend | DEFERRED | Convention/export test hoặc giữ deferred |
| Benchmark percentile baseline | PASS | Ghi environment |
| Production SLO benchmark | DEFERRED | Chỉ nếu có SLO |
| FULLTEXT | DEFERRED | Chỉ khi bottleneck evidence |
| Cursor | DEFERRED | Requirement-driven |
| Cache | DEFERRED | Requirement/benchmark-driven |
| Tests relation | DEFERRED | Verified semantics hoặc giữ deferred |
| Live graph revision | DEFERRED | E2E evidence hoặc giữ deferred |
| LLM/embedding | Not implemented | Ngoài MVP |

## 11. Thứ tự thực hiện Revision 4

```text
1. Ghi product decision Admin-only hoặc per-user authorization.
2. Giữ/kiểm tra timeout wrapper; chọn controlled test hoặc deferred chính thức.
3. Kiểm tra telemetry convention và quyết định metrics.
4. Ghi benchmark environment và product SLO decision.
5. Không thêm FULLTEXT nếu chưa có bottleneck.
6. Không thêm cursor/cache nếu chưa có requirement.
7. Giữ Tests relation/live graph đúng evidence.
8. Chạy CLI/HTTP parity và full regression.
9. Ghi docs/search-code/phase-3/revision-4-rp.md.
```

## 12. Release decision

R4 có thể giữ:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

Đây là kết luận hợp lệ nếu các deferred items được ghi rõ lý do và nằm ngoài bounded MVP contract.

Chỉ nâng lên Full Phase 3 khi product requirement bắt buộc và đã có evidence cho capability tương ứng:

```text
per-user authorization
runtime timeout injection
metrics backend
production SLO/FULLTEXT decision
pagination/cache
Tests relation
live graph revision
```

## 13. Kết luận

Revision 3 đã cung cấp authorization Admin, boundary hardening và percentile baseline. Revision 4 là revision policy/decision, không phải dịp thêm feature speculative:

```text
Admin scope hoặc per-user policy rõ ràng
timeout classification rõ
metrics convention rõ
benchmark/SLO decision rõ
pagination/cache chỉ khi cần
Phase 2 dependencies giữ đúng evidence
```

Core principle:

```text
Verified HTTP API là PASS theo scope đã kiểm chứng.
Deferred phải có lý do kỹ thuật/product rõ.
Không biến wrapper implementation thành runtime acceptance.
Không thêm FULLTEXT/cache/pagination/LLM khi chưa có requirement và evidence.
```
