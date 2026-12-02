# Revision 3 — Hướng dẫn nghiệm thu và hardening Phase 3 Bounded Product API

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-2-rp.md`, `docs/search-code/phase-3/revision-2.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 2: **AUTHENTICATED HTTP SEARCH MVP và BOUNDED PRODUCT API PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 2

Revision 2 đã hoàn thành các phần hardening có thể xác minh:

```text
Authenticated HTTP search: PASS
CLI/HTTP domain parity: PASS
Authentication/project isolation: PASS
Input boundaries: PASS
Structured observability MVP: PASS
Benchmark baseline: PASS
FULLTEXT decision: DEFERRED đúng vì chưa có bottleneck evidence
Cache/cursor/metrics: DEFERRED có chủ đích
```

Trạng thái release chính xác:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

Không cần thêm FULLTEXT, cache hoặc pagination chỉ để tăng số feature. Baseline hiện tại chưa chứng minh cần chúng.

## 2. Đánh giá benchmark

Benchmark hiện có:

```text
fixture: 20 Rust files
exact: 8 ms
Vietnamese alias: 11 ms
path filter: 27 ms
language/keyword: 8 ms
empty result: 8 ms
include related: 90 ms
```

Đây là baseline test sample, chưa phải production load benchmark. Vì vậy kết luận đúng:

```text
FULLTEXT projection: DEFERRED
Lý do: chưa có p50/p95/p99 production traffic/load evidence chứng minh bottleneck.
```

Không dùng sample latency này để tuyên bố API đã đạt production SLO toàn hệ thống.

## 3. Mục tiêu Revision 3

R3 là hardening/decision revision, không phải mở rộng feature hàng loạt.

```text
P0. Đóng hoặc phân loại timeout runtime injection.
P0. Xác minh auth/project authorization policy thực tế.
P1. Mở rộng benchmark thành percentile/load evidence nếu product có SLO.
P1. Quyết định metrics backend theo telemetry convention.
P2. Chỉ triển khai cursor/cache nếu có requirement thật.
P2. Giữ Tests relation/live graph revision ở trạng thái evidence-based.
```

Không triển khai trong R3:

```text
LLM
embedding
FULLTEXT speculative
cache speculative
cursor speculative
semantic graph JS/TS/JSX/TSX/PHP/CSS
```

## 4. P0 — Timeout runtime injection

Report hiện ghi:

```text
timeout: PASS implementation
runtime injection: DEFERRED
```

R3 phải chọn một trong hai hướng.

### Option A — Test runtime timeout

Nếu harness hỗ trợ controlled delay:

```text
1. tạo database/search operation chậm có kiểm soát;
2. gọi HTTP search với timeout policy;
3. xác nhận request trả timeout error chuẩn hóa;
4. xác nhận không retry vô hạn;
5. xác nhận search không mutate index;
6. xác nhận worker/index transaction không bị ảnh hưởng sai.
```

Assertions:

```text
HTTP status/error đúng convention
response không chứa secret/SQL detail
request kết thúc trong bounded timeout
```

### Option B — Deferred chính thức

Nếu không tạo được controlled slow query mà không làm test flaky, ghi:

```text
Timeout bound: PASS implementation
Runtime timeout injection: DEFERRED
Reason: test harness chưa có controlled slow database operation ổn định.
```

Không ghi runtime timeout PASS chỉ vì có wrapper 10 giây.

## 5. P0 — Authorization policy

Revision 2 đã test authentication và project isolation. R3 cần phân biệt:

```text
missing token authentication: PASS
admin RBAC: PASS nếu middleware test chứng minh
per-user project membership: chỉ PASS khi có fixture membership/permission
```

Nếu product chỉ hỗ trợ Admin RBAC ở Phase 3 bounded API, report phải ghi:

```text
Project authorization: Admin-scoped PASS
Per-user project authorization: DEFERRED ngoài current policy
```

Không diễn giải `project ID từ route` là đủ authorization.

Test nếu có policy per-user:

```text
user project A -> được search A
user project A -> bị reject khi search B
user không membership -> reject
include_non_resolved -> permission riêng
candidate snapshot -> không leak
```

## 6. P1 — Production-like benchmark

Chỉ cần làm nếu product có latency/SLO requirement. Nếu không, giữ baseline và ghi deferred.

### 6.1. Benchmark matrix mở rộng

```text
project nhỏ/vừa/lớn
short exact symbol
Vietnamese alias
path filter
language filter
empty result
include_related=false
include_related=true
ambiguous debug
concurrent requests
cold cache/warm cache
```

### 6.2. Metrics

Ghi tối thiểu:

```text
p50
p95
p99
min/max
rows scanned
result count
related count
error/timeout rate
concurrency level
project/file/symbol size
```

Report phải ghi environment:

```text
MariaDB version
schema/migration version
Rust build profile
fixture size
connection pool size
hardware/container constraints
```

### 6.3. FULLTEXT decision

Chỉ thêm `code_index_search` projection nếu:

```text
p95/p99 vượt SLO;
query plan/rows scanned cho thấy bottleneck;
projection có checksum/index_version invalidation;
upsert/delete/rebuild atomic;
backfill và rollback plan có;
CLI/HTTP domain contract không đổi.
```

Nếu chưa đạt, giữ:

```text
FULLTEXT: DEFERRED
```

## 7. P1 — Metrics backend decision

Structured logs hiện PASS MVP. R3 cần quyết định theo repository convention:

### Nếu có telemetry convention

Implement bounded metrics:

```text
code_search_requests_total
code_search_request_duration_ms
code_search_results_count
code_search_related_count
code_search_timeout_total
code_search_db_error_total
```

Tags phải bounded; không dùng raw query/path tùy ý.

Test counter/histogram increment và không log secret.

### Nếu chưa có convention

Giữ:

```text
Metrics backend: DEFERRED
Structured logs: PASS MVP
Reason: chưa có telemetry backend/convention trong repository.
```

Không thêm metric library chỉ cho search nếu toàn application chưa có convention.

## 8. P2 — Cursor và cache

Không triển khai nếu bounded top-N đang đáp ứng MVP.

### Cursor chỉ khi có requirement

Cursor phải bind:

```text
project_id
query/filter fingerprint
sort tuple
index_version
graph_version
resolver_version
authorization scope
```

Test cursor tamper, cross-project, filter mismatch và revision invalidation.

### Cache chỉ khi có requirement/benchmark

Key phải chứa:

```text
project_id
normalized query
all filters
include_related/relation/related_limit/include_non_resolved
index_version
graph_version
resolver_version
authorization scope
```

Invalidate khi revision/resolver/permission thay đổi. Không trả stale như current.

Nếu không có requirement:

```text
Cursor: DEFERRED
Cache: DEFERRED
```

## 9. Phase 2 dependencies

### Tests relation

Giữ deferred cho tới khi có:

```text
schema direction đã xác minh
authoritative resolution/publication semantics
RelatedResult mapping
checksum/version policy
```

Không đưa relation tests vào default API response khi chưa đủ evidence.

### Live graph revision

Chỉ PASS với flow:

```text
filesystem mutation
  -> watcher enqueue
  -> worker index
  -> reconciliation publish
  -> API search đọc graph revision mới
  -> edge cũ không current
```

Nếu chỉ có stale mutation/reconciliation:

```text
repository/reconciliation: PASS
live graph revision: DEFERRED
```

## 10. Regression bắt buộc

Giữ các test đã PASS:

```text
HTTP 401 unauthenticated
project isolation
CLI/HTTP domain parity
query/limit/relation/path boundary
empty result JSON
candidate project scope
publication/version guard
stale exact filtering
related deterministic ordering
```

Mọi thay đổi metrics/pagination/cache/timeout không được làm lệch domain response CLI và HTTP.

## 11. Acceptance matrix Revision 3

| Capability | Revision 2 | Điều kiện R3 |
|---|---|---|
| Authenticated HTTP search | PASS | Không regression |
| CLI/HTTP parity | PASS | Regression pass |
| Authentication | PASS | 401 giữ PASS |
| Project authorization | PASS theo hiện có | Phân loại Admin/per-user rõ |
| Input boundaries | PASS | Không regression |
| Timeout wrapper | PASS implementation | Runtime injection PASS hoặc deferred rõ |
| Structured observability | PASS MVP | Không log secret |
| Metrics backend | DEFERRED | Implement theo convention hoặc giữ deferred |
| Benchmark baseline | PASS | Giữ evidence |
| Production percentile benchmark | DEFERRED | Chỉ nếu có SLO |
| FULLTEXT | DEFERRED | Chỉ khi benchmark chứng minh cần |
| Cursor | DEFERRED | Requirement-driven |
| Cache | DEFERRED | Revision-safe requirement-driven |
| Tests relation | DEFERRED | Verified semantics hoặc giữ deferred |
| Live graph revision | DEFERRED | E2E evidence hoặc giữ deferred |
| LLM/embedding | Not implemented | Ngoài MVP |

## 12. Thứ tự thực hiện R3

```text
1. Phân loại authorization policy hiện tại.
2. Quyết định timeout runtime test hoặc deferred có lý do.
3. Kiểm tra product SLO; nếu có thì chạy production-like benchmark.
4. Ghi FULLTEXT decision dựa trên benchmark.
5. Kiểm tra telemetry convention; implement metrics hoặc giữ deferred.
6. Không thêm cursor/cache nếu chưa có requirement.
7. Giữ Tests relation/live graph đúng evidence.
8. Chạy CLI/HTTP parity và full regression.
9. Ghi docs/search-code/phase-3/revision-3-rp.md.
```

## 13. Release decision

R3 có thể giữ trạng thái:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

Để gọi Full Phase 3, product phải yêu cầu và có evidence cho các capability tương ứng:

```text
authorization policy
runtime timeout
production percentile SLO
metrics backend
pagination/cache
Tests relation/live graph revision
```

Các deferred capability không phải blocker nếu được ghi rõ ngoài bounded MVP scope và không bị trình bày sai là PASS.

## 14. Kết luận

Revision 2 đã đạt bounded HTTP product API và tạo baseline benchmark hợp lệ. Revision 3 nên là bước decision/hardening:

```text
security policy
runtime timeout classification
SLO benchmark decision
telemetry convention
pagination/cache decision
Phase 2 dependency classification
```

Không mở rộng feature theo suy đoán. Code Index/Graph, publication metadata và checksum/version evidence vẫn là source of truth duy nhất.
