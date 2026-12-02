# Revision 5 — Hướng dẫn nghiệm thu ổn định Phase 3 Bounded Product API

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/revision-4-rp.md`, `docs/search-code/phase-3/revision-4.md`, `docs/search-code/phase-3/README.md`.
>
> Kết luận Revision 4: **AUTHENTICATED HTTP MVP và BOUNDED PRODUCT API PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá Revision 4

Revision 4 đã chốt rõ policy và tránh mở rộng sai phạm vi:

```text
Admin-only authorization: PASS
Per-user membership: DEFERRED theo product policy
Cross-project isolation: PASS
Input boundaries: PASS
CLI/HTTP parity: PASS
Timeout wrapper: PASS implementation
Structured observability MVP: PASS
Benchmark environment/percentile baseline: PASS
Metrics/cursor/cache/FULLTEXT: DEFERRED có chủ đích
Tests relation/live graph revision: DEFERRED theo evidence Phase 2
```

Trạng thái chính xác:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
Full Phase 3 product acceptance: PARTIAL
```

## 2. Điểm cần kiểm tra thêm từ báo cáo R4

Báo cáo R4 đã chạy:

```text
cargo fmt --check
cargo check --all-targets
cargo test --test search_api
cargo test --test search_benchmark
```

Nhưng chưa ghi rõ full regression command. R5 phải chạy hoặc ghi rõ:

```bash
cargo test --all-targets --no-fail-fast
```

Nếu full suite không chạy được do môi trường/database, report phải ghi command, lỗi và phạm vi test đã chạy; không ghi `full regression PASS` khi chưa có output thực tế.

## 3. Mục tiêu Revision 5

R5 là revision ổn định hóa và release documentation, không phải mở feature speculative.

```text
P0. Chạy full regression và giữ CLI/HTTP parity.
P0. Kiểm tra Admin-only authorization contract không bị hiểu thành per-user authorization.
P0. Xác nhận bounded API không leak candidate/project data.
P1. Chốt timeout/metrics/pagination/cache/FULLTEXT là deferred có lý do.
P1. Ghi benchmark baseline và giới hạn không phải production SLO.
P2. Giữ Tests relation/live graph revision deferred cho tới khi có evidence.
```

Không triển khai trong R5:

```text
LLM
embedding
FULLTEXT speculative
cache speculative
cursor speculative
per-user membership model nếu chưa có product requirement
```

## 4. P0 — Full regression validation

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
```

Nếu test cần database:

```text
xác nhận DATABASE_URL/schema fixture hợp lệ
ghi số test passed/failed
ghi test bị skipped/deferred
```

Giữ các regression gate:

```text
Phase 1 search
Phase 2 resolved imports/calls/references/dependencies
candidate evidence
publication/version guard
cross-project isolation
CLI JSON process smoke
HTTP contract
CLI/HTTP domain parity
worker watcher existing tests
```

Không dùng riêng `search_api` pass để kết luận toàn repository không regression.

## 5. P0 — Admin-only authorization contract

Policy chính thức của Phase 3 bounded API:

```text
Admin-only authorization: PASS
Per-user project membership: DEFERRED
```

R5 cần giữ test:

```text
thiếu token -> 401
user authenticated nhưng không có Admin role -> 403
Admin được search project theo route
project ID query không thể override path
project khác không leak data
```

Nếu `include_non_resolved` trả candidate paths/symbol snapshots, tiếp tục giới hạn route theo Admin policy.

Không dùng câu “project authorization PASS” nếu thực tế chỉ có Admin RBAC. Wording phải là:

```text
Admin-scoped project access: PASS
Per-user membership authorization: DEFERRED
```

## 6. P0 — Domain response và parity

Giữ cùng `CodeSearchTool` cho CLI/HTTP. R5 phải bảo đảm các field domain không bị lệch:

```text
project_id
query
terms
results order
score
matched_fields
path/symbol/kind/language
sha256
index_version
status
related
resolution_status
resolution_reason
candidates
graph_version
resolver_version
```

Test parity phải so sánh domain JSON, không bắt buộc so sánh HTTP headers hoặc text formatter.

Các option phải có semantics giống nhau:

```text
language
path
kind
limit
include_related
relation
related_limit
include_non_resolved
```

## 7. P0 — Bounded request safety

Giữ constants dùng chung:

```text
MAX_QUERY_CHARS = 512
MAX_SEARCH_LIMIT = 50
SEARCH_TIMEOUT_SECS = 10
```

Test:

```text
query rỗng/whitespace -> 400
query vượt 512 -> 400
limit = 0 -> 400
limit > 50 -> 400
related_limit > 50 -> 400
relation ngoài whitelist -> 400
path traversal/absolute path -> 400
empty valid query result -> 200 JSON
```

Search request không được:

```text
scan filesystem
mutate index
enqueue job
load graph vô hạn
retry DB vô hạn
```

## 8. Timeout policy

R4 đã phân loại:

```text
Timeout wrapper: PASS implementation
Runtime timeout injection: DEFERRED
```

R5 không được đổi thành runtime PASS nếu chưa có controlled slow DB harness.

Nếu có test harness ổn định, có thể thêm:

```text
controlled slow search
bounded timeout response
no infinite retry
no index mutation
```

Nếu chưa có:

```text
Runtime timeout injection: DEFERRED
Reason: không có controlled slow database operation ổn định.
```

## 9. Observability policy

Structured logs là observability MVP:

```text
project_id theo policy
query fingerprint
limit/result count
duration
index_version/graph_version/resolver_version
request outcome
```

Không log:

```text
raw query nếu chứa dữ liệu nhạy cảm
password/token
source content
SQL credential
candidate data không cần thiết
```

Metrics backend tiếp tục deferred nếu repository chưa có telemetry convention:

```text
Metrics backend: DEFERRED
Reason: chưa có registry/export/convention chung.
```

Không thêm metric dependency chỉ cho search mà không có application-level design.

## 10. Benchmark và FULLTEXT

Benchmark R4 là baseline fixture:

```text
MariaDB 11.8.9
Rust debug test build
20 Rust files
10 samples/case
```

Các giá trị p50/p95/p99 chỉ là fixture evidence, không phải production SLO.

Giữ quyết định:

```text
FULLTEXT: DEFERRED
```

Chỉ mở FULLTEXT nếu có:

```text
product latency SLO;
p95/p99 vượt SLO;
query plan/rows scanned chứng minh bottleneck;
checksum/index_version invalidation design;
backfill/rollback strategy;
CLI/HTTP domain contract không đổi.
```

Không thêm projection vì benchmark fixture có include-related 47–60 ms nếu chưa có SLO/context production.

## 11. Pagination và cache

Bounded top-N hiện là contract MVP:

```text
limit tối đa 50
related_limit tối đa 50
```

Giữ:

```text
Cursor pagination: DEFERRED — chưa có requirement
Cache: DEFERRED — chưa có requirement và revision-safe design
```

Nếu tương lai triển khai cursor, bind project/query/filter/revision/auth scope. Nếu triển khai cache, invalidate theo index/graph/resolver/permission revision.

## 12. Phase 2 deferred dependencies

### Tests relation

Tiếp tục:

```text
Tests relation: DEFERRED
```

Lý do:

```text
chưa xác minh resolution/publication/version semantics
chưa có contract mapping vào RelatedResult
```

Không đưa tests relation vào HTTP default response như verified relation.

### Live graph revision

Tiếp tục:

```text
Live graph revision: DEFERRED
```

Lý do:

```text
chưa có E2E watcher -> worker -> reconciliation -> API search assertion
```

Watcher/index filesystem flow có thể PASS riêng, nhưng không gọi đó là live graph publication acceptance.

## 13. Acceptance matrix Revision 5

| Capability | R4 | Điều kiện R5 |
|---|---|---|
| Authenticated HTTP search | PASS | Không regression |
| Admin authorization | PASS | 401/403/route scope pass |
| Per-user membership | DEFERRED | Giữ deferred nếu không có product requirement |
| Cross-project isolation | PASS | Không regression |
| Input boundaries | PASS | Giữ boundary tests |
| Timeout wrapper | PASS implementation | Giữ constant/wrapper |
| Runtime timeout injection | DEFERRED | Controlled test hoặc giữ deferred |
| CLI/HTTP parity | PASS | Domain parity pass |
| Structured observability | PASS MVP | Không log secret |
| Metrics backend | DEFERRED | Convention/export hoặc giữ deferred |
| Benchmark baseline | PASS | Ghi environment và scope |
| Production SLO/FULLTEXT | DEFERRED | Requirement/production evidence-driven |
| Cursor pagination | DEFERRED | Requirement-driven |
| Cache | DEFERRED | Requirement/revision-safe design-driven |
| Tests relation | DEFERRED | Verified semantics mới mở |
| Live graph revision | DEFERRED | E2E evidence mới mở |
| LLM/embedding | Not implemented | Ngoài MVP |

## 14. Thứ tự thực hiện R5

```text
1. Chạy cargo fmt/check/full test regression.
2. Giữ Admin-only wording và 401/403/project-scope tests.
3. Chạy CLI/HTTP parity regression.
4. Chạy boundary/empty-result/security regression.
5. Xác nhận structured logs không lộ secret.
6. Ghi benchmark environment và giới hạn fixture baseline.
7. Giữ timeout runtime injection/metrics/cursor/cache/FULLTEXT deferred nếu chưa có evidence.
8. Giữ Tests relation/live graph revision deferred với reason hiện tại.
9. Ghi docs/search-code/phase-3/revision-5-rp.md theo capability matrix.
```

## 15. Release decision

R5 có thể nghiệm thu:

```text
Authenticated HTTP Search MVP: PASS
Phase 3 bounded product API: PASS theo verified scope
```

Full Phase 3 vẫn là:

```text
PARTIAL
```

đây là kết luận hợp lệ vì các capability ngoài bounded MVP đã được phân loại rõ:

```text
per-user membership
runtime timeout injection
metrics backend
production SLO/FULLTEXT
cursor/cache
Tests relation
live graph revision
```

Chỉ gọi `Full Phase 3 product acceptance: PASS` khi product requirement bắt buộc các capability trên và từng capability có evidence tương ứng.

## 16. Kết luận

Revision 4 đã chốt Admin-only policy, bounded constants và benchmark environment. Revision 5 nên đóng release documentation và regression, không thêm feature speculative:

```text
full regression
Admin authorization wording
CLI/HTTP parity
bounded request safety
structured observability
benchmark baseline
explicit deferred decisions
```

Nguyên tắc cuối:

```text
Verified scope phải được nói đúng.
Admin-only không phải per-user authorization.
Timeout wrapper không phải runtime timeout acceptance.
Fixture benchmark không phải production SLO.
Deferred có lý do không phải failure, nhưng cũng không được ghi thành PASS.
Code Index/Graph và publication evidence vẫn là source of truth.
```
