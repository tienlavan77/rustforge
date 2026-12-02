# Revision 6 — Hướng dẫn duy trì và mở rộng có điều kiện Phase 3

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-5-rp.md`, `docs/search-code/phase-3/revision-5.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 5: **FULL REGRESSION PASS / AUTHENTICATED HTTP MVP VÀ BOUNDED PRODUCT API PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 5

Revision 5 đã đạt release regression đầy đủ:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS
```

Các gate chính đều PASS:

```text
Admin-scoped authorization
cross-project result/candidate isolation
CLI/HTTP domain parity
input boundary/error contract
empty result JSON
candidate/publication/version/stale filtering
related deterministic ordering
worker watcher filesystem/index flow
```

Một migration test bị `ignored` vì cần database isolated riêng; đây không phải failure và phải tiếp tục được ghi rõ trong report.

Trạng thái chính xác:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

## 2. Mục tiêu Revision 6

R6 không cần thêm code feature nếu product scope vẫn là bounded Admin-scoped search API. Mục tiêu là quản lý release và chỉ mở rộng khi có requirement/evidence:

```text
P0. Giữ full regression xanh.
P0. Giữ Admin-only policy và deferred wording chính xác.
P1. Đưa benchmark baseline vào release documentation/monitoring decision.
P1. Quyết định có cần production SLO/load test hay không.
P2. Chỉ triển khai metrics/cursor/cache/FULLTEXT khi có requirement.
P2. Giữ Tests relation/live graph revision deferred cho tới khi evidence đủ.
```

Không triển khai speculative feature chỉ để thay đổi trạng thái `PARTIAL` thành `PASS`.

## 3. P0 — Release maintenance

Mọi thay đổi search/API phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Các regression bắt buộc:

```text
401 missing token
403 authenticated non-admin
Admin route/project scope
cross-project result/candidate isolation
CLI/HTTP domain parity
query/limit/related_limit/relation/path boundaries
empty result JSON
candidate evidence
publication/version guard
stale exact filtering
related deterministic ordering
worker watcher create/modify/delete/checksum race/rename
```

Không được chỉ chạy `search_api` rồi gọi toàn bộ product API PASS.

## 4. P0 — Authorization policy lock

Policy hiện tại phải được giữ nguyên trong code/documentation:

```text
Admin-scoped project access: PASS
Per-user project membership authorization: DEFERRED by product policy
```

`include_non_resolved` vẫn thuộc Admin-scoped route.

Không được dùng wording mơ hồ:

```text
project authorization: PASS
```

nếu implementation chưa có membership model. Wording đúng phải phân biệt Admin RBAC với per-user membership.

Nếu product sau này yêu cầu per-user access, đó là feature riêng, cần:

```text
membership schema/policy
authorization service/middleware
cross-project negative tests
candidate/debug permission tests
audit update
```

## 5. P1 — Benchmark và production SLO decision

Benchmark hiện là fixture evidence:

```text
MariaDB 11.8.9-MariaDB-4ubuntu2
Rust debug test build
20 Rust files
10 samples/case
```

Không diễn giải thành production SLO.

### Nếu chưa có SLO

Giữ:

```text
Production SLO/load benchmark: DEFERRED
FULLTEXT: DEFERRED
```

### Nếu product đưa SLO

Tạo load benchmark có:

```text
project sizes thực tế
concurrency
cold/warm database
include_related false/true
exact/alias/path/empty queries
error/timeout rate
p50/p95/p99
rows scanned/query plan
```

Chỉ quyết định FULLTEXT khi bottleneck được đo và có invalidation/backfill/rollback design.

## 6. P1 — Observability decision

Structured logs hiện là observability MVP:

```text
query fingerprint
project scope theo policy
limit/result count
duration
index/graph/resolver revisions
request outcome
```

Metrics backend tiếp tục deferred khi application chưa có telemetry convention:

```text
Metrics backend: DEFERRED
Reason: chưa có metric registry/export convention chung.
```

Nếu sau này implement, metrics phải bounded và không chứa:

```text
raw query
secret/token
source content
unbounded arbitrary path/project labels
```

## 7. P2 — Cursor pagination và cache

Bounded top-N đã PASS theo verified scope:

```text
limit <= 50
related_limit <= 50
```

Không triển khai cursor/cache nếu chưa có requirement hoặc performance evidence.

Nếu có requirement:

### Cursor

Bind cursor với:

```text
project_id
query/filter fingerprint
sort tuple
index_version
graph_version
resolver_version
authorization scope
```

Reject cursor tampered, khác project, khác filter hoặc revision incompatible.

### Cache

Key gồm:

```text
project_id
normalized query
all filters
related options
index_version
graph_version
resolver_version
authorization scope
```

Invalidate khi index/graph/resolver/permission thay đổi. Cache không bypass authorization hoặc trả stale như current.

## 8. P2 — Tests relation và live graph revision

Giữ nguyên trạng thái deferred:

```text
Tests relation: DEFERRED
Live graph revision: DEFERRED
```

### Tests relation

Chỉ mở khi có:

```text
resolution/publication/version semantics
RelatedResult mapping
checksum/status policy
production-path fixture
```

### Live graph revision

Chỉ mở khi test harness có thể chứng minh:

```text
filesystem mutation
-> watcher enqueue
-> worker indexing
-> reconciliation publication
-> API/CLI search reads new graph revision
-> old edge is not current
```

Worker watcher create/modify/delete PASS không đồng nghĩa live graph publication N → N+1 PASS.

## 9. Release/report wording

Report tiếp theo phải dùng capability matrix như sau:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

Các deferred phải ghi đủ:

```text
capability
status
reason
scope impact
condition to reopen
```

Ví dụ:

```text
Runtime timeout injection: DEFERRED
Reason: no stable controlled slow DB harness
Reopen when: timeout integration harness exists or production SLO requires it
```

## 10. Khi nào được nâng Full Phase 3

Chỉ nâng trạng thái khi product requirement thực sự yêu cầu và có evidence cho các capability tương ứng:

```text
per-user authorization nếu cần
runtime timeout injection nếu cần
production SLO/load benchmark nếu cần
metrics backend nếu cần
cursor pagination nếu cần
cache nếu cần
Tests relation nếu cần
live graph revision nếu cần
```

Không bắt buộc tất cả deferred phải triển khai để bounded MVP được sử dụng. Nhưng không được gọi Full Phase 3 nếu các capability product-required chưa có evidence.

## 11. Acceptance matrix Revision 6

| Capability | R5 | Revision 6 policy |
|---|---|---|
| Full regression | PASS | Giữ xanh sau mọi thay đổi |
| Authenticated HTTP search | PASS | Không regression |
| Admin authorization | PASS | Policy lock |
| Per-user membership | DEFERRED | Chỉ mở khi product yêu cầu |
| Cross-project isolation | PASS | Regression bắt buộc |
| Input/error boundaries | PASS | Regression bắt buộc |
| Timeout wrapper | PASS implementation | Giữ 10s bound |
| Runtime timeout injection | DEFERRED | Chỉ mở khi có harness/SLO |
| CLI/HTTP parity | PASS | Regression bắt buộc |
| Structured observability | PASS MVP | Giữ không-secret policy |
| Metrics backend | DEFERRED | Convention-driven |
| Benchmark baseline | PASS fixture | Không gọi production SLO |
| FULLTEXT | DEFERRED | Bottleneck-driven |
| Cursor pagination | DEFERRED | Requirement-driven |
| Cache | DEFERRED | Revision-safe/requirement-driven |
| Tests relation | DEFERRED | Evidence-driven |
| Live graph revision | DEFERRED | E2E harness-driven |
| LLM/embedding | Not implemented | Ngoài bounded MVP |

## 12. Thứ tự thực hiện Revision 6

```text
1. Giữ release regression commands trong CI.
2. Lock Admin-only authorization wording/policy.
3. Giữ CLI/HTTP parity and security gates.
4. Đưa benchmark fixture vào baseline documentation.
5. Hỏi/ghi product SLO trước khi load benchmark.
6. Không thêm metrics/cursor/cache/FULLTEXT nếu chưa có requirement.
7. Theo dõi nhu cầu Tests relation/live graph revision.
8. Nếu có requirement mới, mở capability riêng với plan/test/evidence.
9. Ghi phase-3/revision-6-rp.md theo capability matrix.
```

## 13. Kết luận

Revision 5 đã chứng minh Phase 3 bounded product API ổn định qua full regression. Revision 6 nên giữ chất lượng và quản lý phạm vi:

```text
bounded Admin-scoped HTTP search: PASS
full regression: PASS
deferred capabilities: explicit and honest
```

Không cần thêm feature để đạt một nhãn PASS rộng hơn. Khi có nhu cầu thật, mỗi capability deferred sẽ được mở bằng requirement, code, fixture và evidence riêng.
