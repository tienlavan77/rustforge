# Revision 1 — Kiểm tra nghiệm thu Phase 3 MVP

> Ngày kiểm tra: 2026-12-01
>
> Tài liệu đối chiếu: `docs/search-code/phase-3/REPORT.md` và kế hoạch `docs/search-code/phase-3/README.md`.
>
> Kết luận: **HTTP MVP PASS THEO VERIFIED SCOPE / FULL PHASE 3 PARTIAL**.

## 1. Đánh giá tổng quát

Phase 3 đã có HTTP search API authenticated, bounded và dùng chung `CodeSearchTool` với CLI. Đây là bước productization đúng hướng.

Trạng thái hiện tại:

```text
Authenticated HTTP search: PASS
Shared CLI/HTTP tool: PASS
Project route/RBAC scope: PASS theo middleware hiện có
Validation/limits/timeout: PASS
Checksum/index/graph evidence: PASS
HTTP contract test: PASS
Full Phase 3 MVP: PARTIAL
```

Không nên gọi toàn bộ Phase 3 hoàn tất vì các gate parity, metrics backend, pagination, cache và benchmark vẫn deferred/partial.

## 2. Phần đã đạt

### 2.1. HTTP endpoint dùng chung tool

Endpoint đã triển khai:

```http
GET /api/projects/{id}/search
```

HTTP handler dùng chung `CodeSearchTool`, không tạo SQL hoặc graph logic riêng. Đây là điều kiện kiến trúc quan trọng để CLI và HTTP không có hai behavior search khác nhau.

### 2.2. Project scope và middleware

Project ID lấy từ path, không lấy từ query để override scope.

Route dùng:

```text
Authentication middleware
Admin RBAC middleware hiện có
project route scope
```

Cần giữ negative test cho cross-project và unauthorized access khi mở rộng API.

### 2.3. Request bounds

Đã có:

```text
query tối đa 512 ký tự
limit tối đa 50
related_limit tối đa 50
relation whitelist
timeout 10 giây
```

Đây là baseline cần thiết để API không nhận request không giới hạn.

### 2.4. Evidence response

Response có thêm:

```text
graph_version
resolver_version
```

Cùng với các evidence đã có:

```text
sha256
index_version
resolution_status
resolution_reason
```

Không được bỏ các field này khi thêm pagination/cache hoặc refactor response.

### 2.5. HTTP contract test

Đã kiểm tra:

```text
unauthenticated -> 401
authenticated search -> JSON domain contract
invalid limit -> 400
```

Các test này chứng minh route cơ bản và validation hoạt động, nhưng chưa đủ để chứng minh parity byte-for-byte với CLI.

## 3. Các phần còn thiếu

## 3.1. CLI/HTTP parity fixture — P0

Report ghi `domain tool dùng chung` nhưng dedicated parity test vẫn chưa có. Cần thêm test cùng một fixture và cùng request semantics:

```text
CLI --json
HTTP GET /api/projects/{id}/search
```

So sánh domain response sau khi bỏ wrapper khác nhau:

```text
project_id
query/terms
results order
score
matched_fields
path/symbol/kind/language
sha256/index_version/status
related relation/status/reason
candidate evidence
graph_version/resolver_version
```

Không nhất thiết so sánh raw bytes nếu HTTP có header/wrapper khác CLI, nhưng domain result phải giống nhau.

Bắt buộc kiểm tra:

```text
same query -> same ordering
same filters -> same result count
same include_related -> same related evidence
same stale/ambiguous policy
```

## 3.2. Authorization negative coverage — P0

Report xác nhận middleware hiện có, nhưng cần test runtime rõ:

```text
unauthenticated -> 401
user không có quyền project -> status policy đã định nghĩa
project A token không đọc project B
include_non_resolved bị giới hạn theo role/policy
```

Không chỉ test authentication thiếu token. Phải test authorization theo project.

Nếu hệ thống hiện chỉ có Admin RBAC, report phải ghi chính xác:

```text
Admin authorization: PASS
per-user project authorization: DEFERRED hoặc chưa có trong product policy
```

Không tuyên bố project authorization đầy đủ nếu chỉ kiểm tra role admin.

## 3.3. Structured logs chưa phải metrics backend

Report đã ghi structured log, nhưng capability metrics backend vẫn `DEFERRED`. Cần quyết định:

```text
- giữ logs là observability MVP và ghi metrics backend deferred;
- hoặc thêm counter/histogram backend theo telemetry convention hiện có.
```

Nếu thêm metrics, tối thiểu đo:

```text
request count
latency histogram
result count
empty result count
DB error count
timeout count
related count
stale filtered count
```

Không log raw query/token/source/secret.

## 3.4. Pagination/cursor — deferred có chủ đích

Cursor pagination chưa phải blocker cho bounded MVP nếu product scope chỉ cần top 50. Tuy nhiên phải ghi rõ:

```text
Phase 3 MVP: bounded top-N only
Cursor pagination: Phase 3.1 deferred
```

Nếu triển khai cursor, cursor phải bind:

```text
project_id
query/filter fingerprint
index_version
graph_version
sort tuple
authorization scope
```

Không dùng cursor của project/query khác.

## 3.5. Cache — deferred có chủ đích

Không thêm cache trước khi revision safety rõ ràng. Nếu thêm cache, key bắt buộc có:

```text
project_id
normalized query
all filters
include_related/relation
index_version
graph_version
resolver_version
authorization scope
```

Invalidate khi bất kỳ revision hoặc permission scope nào thay đổi.

Cache không được biến stale/ambiguous thành current.

## 3.6. Benchmark/FULLTEXT — chưa được quyết định bằng đo đạc

Chưa nên thêm FULLTEXT projection chỉ vì có kế hoạch. Cần benchmark các nhóm:

```text
short exact symbol
Vietnamese alias query
path-filtered query
large project
include_related=false
include_related=true
ambiguous debug
```

Ghi:

```text
p50/p95/p99 latency
rows scanned
result count
related count
cold/warm behavior
```

Chỉ thêm `code_index_search` projection nếu query plan/latency chứng minh cần và projection giữ checksum/index/version invalidation đúng.

## 3.7. Tests relation và live graph revision vẫn deferred

Đây là dependency từ Phase 2:

```text
Tests relation semantics: DEFERRED
Live graph revision sau watcher: DEFERRED
```

Không được API report hai capability này là PASS chỉ vì HTTP endpoint đã hoạt động. Nếu include related dùng các relation đã verified thì ghi rõ scope; relation deferred không được đưa vào default như đã verified.

## 4. Security và reliability review

### 4.1. Query bounds

Cần test thêm:

```text
query > 512 bị reject
limit = 0 bị reject
limit > 50 bị reject
related_limit > 50 bị reject
relation không whitelist bị reject
```

### 4.2. Timeout

Timeout 10 giây cần có test hoặc ít nhất injection/controlled database case để chứng minh:

```text
request timeout trả error chuẩn hóa
không retry vô hạn
không mutate index
```

### 4.3. Error information

Unauthorized/not-found policy cần tránh leak project existence nếu product security policy yêu cầu. Đối chiếu error convention hiện có trước khi thay status code.

### 4.4. Non-resolved debug

`include_non_resolved` cần được permission-gate nếu response expose candidate paths/symbol snapshots. Admin middleware hiện tại không tự động chứng minh mọi user role đều được phép debug evidence.

## 5. Acceptance matrix Revision 1

| Capability | Trạng thái hiện tại | Revision 1 action |
|---|---|---|
| Authenticated HTTP search | PASS | Giữ contract |
| Shared CLI/HTTP tool | PASS | Thêm parity fixture |
| Project route scope | PASS | Thêm cross-project negative test |
| Authentication | PASS | Giữ 401 test |
| Project authorization | PASS theo admin middleware | Xác định per-project policy |
| Query/limit/relation validation | PASS | Bổ sung boundary tests |
| Timeout | PASS implementation | Thêm controlled timeout evidence |
| Checksum/index/graph evidence | PASS | Không regression |
| HTTP contract | PASS | Mở rộng error/empty cases |
| CLI/HTTP parity | PARTIAL | Dedicated domain parity test |
| Metrics backend | DEFERRED | Giữ deferred hoặc thêm telemetry |
| Cursor pagination | DEFERRED | Ghi Phase 3.1 |
| Cache | DEFERRED | Chỉ thêm sau revision design |
| Benchmark/FULLTEXT | DEFERRED | Benchmark trước quyết định |
| Tests relation | DEFERRED | Giữ scope rõ |
| Live graph revision | DEFERRED | Không tuyên bố API đã giải quyết |
| LLM/embedding | Không triển khai | Giữ ngoài MVP |

## 6. Thứ tự thực hiện Revision 1

```text
1. Thêm CLI/HTTP domain parity fixture.
2. Thêm authorization cross-project negative test.
3. Thêm boundary tests cho query/limit/related_limit/relation.
4. Thêm empty result và invalid request contract tests.
5. Thêm controlled timeout test nếu test harness hỗ trợ.
6. Quyết định metrics backend deferred hoặc implement theo convention hiện có.
7. Benchmark trước khi quyết định FULLTEXT.
8. Không thêm cache/pagination nếu chưa có requirement và revision contract.
9. Chạy full validation.
10. Ghi phase-3/revision-1-rp.md với evidence PASS/PARTIAL/DEFERRED.
```

## 7. Release decision

Phase 3 MVP hiện có thể gọi:

```text
Authenticated HTTP Search MVP: PASS theo verified scope
```

Chưa được gọi:

```text
Full Phase 3 product acceptance: PASS
```

Full acceptance cần tối thiểu:

```text
CLI/HTTP parity PASS
authorization negative coverage PASS
bounded validation/timeout PASS
revision evidence giữ nguyên
metrics/cursor/cache/benchmark được phân loại rõ
Phase 2 deferred dependencies không bị trình bày như PASS
```

## 8. Kết luận

Phase 3 đã chuyển thành công search tool/CLI thành authenticated HTTP MVP. Công việc tiếp theo là hardening và đo đạc, không phải thêm LLM ngay:

```text
HTTP MVP
  -> CLI/HTTP parity
  -> authorization negative coverage
  -> bounded/error/timeout tests
  -> observability decision
  -> benchmark
  -> cache/pagination chỉ khi có nhu cầu thật
```

Nguyên tắc giữ nguyên:

```text
CLI và HTTP dùng chung CodeSearchTool.
Code Index/Graph là source of truth.
Không trả stale như current.
Không để candidate/ambiguous thành exact.
Không log secret/source không cần thiết.
Không thêm FULLTEXT/embedding/LLM trước khi có evidence và benchmark.
