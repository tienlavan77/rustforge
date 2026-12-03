# Phase 4 — Revision-safe live graph, scale và semantic extensions có kiểm chứng

> Ngày lập kế hoạch: 2026-12-02
>
> Tiền đề: Phase 3 bounded product release đã PASS theo verified scope. Remote GitHub Actions run `46840173734` đã PASS trên branch `ci/phase3-search-validation`. Phase 3 report vẫn ghi rõ các capability ngoài bounded MVP là `DEFERRED/PARTIAL`.
>
> Nguyên tắc: Phase 4 chỉ mở capability khi có evidence từ code/index/database/runtime thật của ForgeRust. Không dùng LLM, embedding hoặc tên symbol để tự phát minh path, relation hay graph edge. Mọi semantic result phải fallback được về deterministic Code Index/Code Graph search.

## 1. Mục tiêu Phase 4

Phase 4 không phải là tiếp tục mở rộng bounded MVP một cách không giới hạn. Mục tiêu là đóng có kiểm chứng các capability đã được R10 ghi nhận là deferred, theo thứ tự ưu tiên và điều kiện mở rõ ràng:

```text
watcher mutation
  -> durable job
  -> worker indexing
  -> reconciliation
  -> current graph publication N -> N+1
  -> HTTP/CLI search đọc revision mới
  -> stale revision bị loại bỏ
```

Các mục tiêu chính:

1. Xây dựng E2E harness chứng minh live graph revision sau mutation thật.
2. Xác minh tests relation từ schema/row direction đến publication/version và response contract; chỉ bật khi semantics đủ evidence.
3. Đo scale/performance trên workload đại diện trước khi cân nhắc FULLTEXT hoặc projection riêng.
4. Chỉ triển khai cursor pagination/cache nếu requirement hoặc degradation evidence yêu cầu.
5. Đặt nền semantic extension có kiểm soát cho embeddings, LLM query expansion và cross-language support; không biến chúng thành dependency của search core.

## 2. Trạng thái đầu vào

### Đã PASS và phải bảo vệ

```text
Phase 1 deterministic human-language search
Phase 2 evidence-backed imports/calls/references/dependencies
Candidate/publication/version/stale policy
Project and candidate isolation
Phase 3 authenticated HTTP Search MVP
CLI/HTTP domain parity
Bounded query/limit/relation validation
Structured observability không log secret
Local validation và remote GitHub Actions runtime
```

### Đang DEFERRED/PARTIAL và là ứng viên Phase 4

| Capability | Trạng thái đầu vào | Điều kiện mở |
|---|---|---|
| Live graph revision | DEFERRED | E2E watcher → worker → reconcile → API/CLI fixture ổn định |
| Tests relation | DEFERRED | Direction, resolution, publication/version và response semantics được xác minh |
| Production SLO/FULLTEXT | DEFERRED | Load/query-plan evidence chứng minh LIKE/token search không đạt SLO |
| Cursor pagination | DEFERRED | Requirement hoặc bounded top-N degradation |
| Cache | DEFERRED | Requirement + revision-safe invalidation contract |
| Per-user membership | DEFERRED | Product requirement/schema và negative tests |
| Metrics backend | DEFERRED | Telemetry registry/export convention của application |
| Embedding | Not implemented | Semantic requirement, model/version/checksum policy và budget |
| LLM query expansion | Not implemented | Semantic requirement, privacy policy và deterministic fallback |
| Cross-language resolution | PARTIAL/DEFERRED | Parser production path + real rows + reconciliation + integration evidence |

Không coi bảng, parser smoke test hoặc kế hoạch là evidence PASS.

## 3. Không nằm trong Phase 4 mặc định

```text
- không sửa bounded search/API contract nếu không có regression test;
- không đưa LLM/embedding vào đường chạy bắt buộc của search;
- không để LLM tạo path, symbol, target hoặc relation;
- không dùng ambiguous candidate làm resolved authorization hoặc exact result;
- không thêm FULLTEXT/caching/cursor chỉ vì dự đoán;
- không mở tests relation khi chưa xác minh direction/publication/version semantics;
- không tuyên bố live graph PASS chỉ vì watcher đã enqueue job;
- không scan toàn bộ filesystem hoặc rebuild index từ search request;
- không log source secret, token, password, raw credential URI hoặc source content không cần thiết;
- không mở JS/TS/JSX/TSX/PHP/CSS semantic support nếu chưa có production-path evidence riêng.
```

## 4. Workstream và thứ tự ưu tiên

### Workstream A — Live graph revision E2E (P0)

Mục tiêu là chứng minh một mutation source thật đi hết pipeline và search chỉ nhìn thấy graph publication hiện hành:

```text
create/modify/delete source
  -> notify watcher event
  -> durable `code_index_jobs` row
  -> worker claim/heartbeat/complete
  -> file/symbol/import relation update
  -> reconciliation
  -> graph publication revision tăng
  -> API/CLI trả checksum/index_version/graph_version mới
  -> edge cũ stale hoặc bị loại khỏi exact result
```

Phải dùng project fixture và database rows thật. Test phải ghi nhận tối thiểu:

```text
project_id
source path
old/new source_sha256
old/new index_version
old/new graph_version hoặc graph_index_version
job status transition
relation resolution_status
API/CLI response evidence
```

Acceptance không được suy ra từ log “enqueue thành công”. `watcher enqueue != source indexed successfully != graph published successfully`.

### Workstream B — Tests relation semantics (P0 sau A hoặc song song schema audit)

Trước khi code, đọc migration/model/repository/fixture thật để xác định:

```text
code_index_tests.test_file_id -> source_file_id hay chiều ngược lại
row có project_id không
row có checksum/index_version/publication guard không
cách map sang RelatedResult là test_file -> source hay source -> test
stale/delete behavior
```

Chỉ triển khai khi direction và publication semantics được xác minh bằng row/database evidence. Nếu schema hiện tại không đủ, deliverable là một report `DEFERRED` có lý do cụ thể và migration/design proposal riêng; không ép status thành PASS.

### Workstream C — Scale baseline và query-plan evidence (P1)

Mở rộng benchmark hiện có từ fixture nhỏ sang workload đại diện:

```text
exact symbol
Vietnamese alias
path/language/kind filter
empty result
large project
include_related false/true
ambiguous candidate debug
cold/warm database
concurrent bounded requests
```

Ghi nhận:

```text
p50/p95/p99 latency
error/timeout rate
result/related counts
rows examined hoặc EXPLAIN evidence
index size/maintenance cost nếu projection được thử
```

Chỉ đề xuất FULLTEXT/projection khi có bottleneck và query-plan evidence, đồng thời giữ nguyên checksum/version contract.

### Workstream D — Cursor pagination và cache (P1, requirement-driven)

Chỉ mở khi top-N bounded contract không còn đủ hoặc benchmark chứng minh degradation.

Cursor phải bind:

```text
project_id
normalized query
language/path/kind/relation filters
score/path/symbol_key tie-breaker
authorization scope
expiry/version nếu có
```

Cache key phải bao gồm:

```text
project_id
normalized request fingerprint
index_version
graph_version
graph_index_version
resolver_version
authorization scope
```

Cache phải invalid khi publication/index/resolver/permission thay đổi. Không cache stale exact result hoặc bỏ qua project authorization.

### Workstream E — Semantic extensions (P2, opt-in)

#### Embedding

Embedding chỉ được rerank/candidate existing result; không tạo path hoặc relation mới. Mỗi row phải gắn:

```text
project_id
content_checksum
index_version
embedding_model
model_version
status
```

Checksum đổi thì embedding stale. Model đổi thì không dùng row cũ như current.

#### Optional LLM query expansion

LLM chỉ được sinh terms/filter có schema giới hạn. SearchRepository/CodeSearchTool vẫn là source of truth:

```text
LLM unavailable -> deterministic fallback
LLM không tạo path/symbol/relation
expanded terms/model/version được audit
secret/source không cần thiết không được gửi ra ngoài
```

Việc dùng LLM phải có product/privacy approval riêng và không nằm trong bounded search core.

#### Cross-language support

JS/TS/JSX/TSX/PHP/CSS chỉ được mở từng ngôn ngữ khi có đủ:

```text
real source fixture
parser production path
actual index rows
actual reconciliation rows
resolution status
checksum/version/publication evidence
integration test
```

## 5. Kiến trúc và code boundaries

Giữ nguyên source of truth hiện tại:

```text
src/modules/tools/code_search.rs
  -> shared deterministic orchestration

src/modules/code_index/search_repository.rs
  -> project-scoped database queries

src/modules/code_index/job_queue.rs
  -> durable jobs/lease/retry transitions

src/worker/file_watcher.rs
  -> filesystem events and enqueue only

src/modules/code_index/graph_reconciliation.rs
  -> evidence-backed graph publication

HTTP route/CLI
  -> adapters gọi chung search tool
```

Phase 4 không được tạo SQL hoặc graph resolution riêng trong HTTP handler/CLI. Nếu thêm repository cho benchmark, pagination, cache hoặc tests relation, phải giữ project scope và publication/version guards.

## 6. Contract và invariants bắt buộc

Mọi Phase 4 change phải giữ:

```text
project_id không thể bị override bằng query input
cross-project rows/candidates không leak
ambiguous/unresolved/stale không được trả như resolved/current
sha256/index_version/graph_version evidence không bị bỏ
CLI/HTTP domain result parity
query/limit/related limit vẫn bounded
search không mutate index
watcher enqueue không được gọi là graph publication
secret-safe structured logs
```

Nếu thêm response field, field phải có nguồn từ row/database/runtime evidence thật. Không thêm field để mô tả capability chưa triển khai.

## 7. Test và acceptance plan

### 7.1. Regression bắt buộc trước mọi merge

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu thay đổi watcher/worker/database:

```bash
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
```

### 7.2. Live graph acceptance

PASS chỉ khi test chứng minh:

```text
source mutation detected
job persisted and claimed
worker indexing completed
new checksum/version persisted
reconciliation published current graph
API/CLI reads new revision
old stale edge/result excluded
failure/retry path is observable and bounded
```

### 7.3. Tests relation acceptance

PASS chỉ khi có:

```text
authoritative schema direction
real fixture rows
project isolation
current publication/version guard
resolved/stale/delete behavior
stable RelatedResult mapping
CLI/HTTP parity if exposed
```

Nếu thiếu một điều kiện, giữ `DEFERRED`.

### 7.4. Scale/pagination/cache acceptance

Không gọi PASS bằng benchmark một fixture nhỏ. Cần:

```text
representative workload definition
repeatable benchmark command
p50/p95/p99 output
query-plan evidence
bounded concurrency result
revision invalidation tests nếu có cache
stable cursor/order tests nếu có pagination
```

### 7.5. Semantic acceptance

Mỗi semantic extension cần chứng minh:

```text
deterministic fallback
model/version/checksum policy
privacy/secret boundary
no invented path/relation
actual indexed candidate evidence
integration test
```

## 8. Release gates Phase 4

### PASS

```text
Phase 3 regression không đổi
Live graph revision E2E PASS cho capability đã claim
Tests relation PASS chỉ khi semantics verified; nếu không report DEFERRED
Scale decision dựa benchmark/query-plan evidence
Pagination/cache chỉ PASS kèm contract và invalidation tests
Semantic extension chỉ PASS khi opt-in, evidence-backed và fallback deterministic
Remote CI run PASS cho branch/release commit
```

### PARTIAL/DEFERRED hợp lệ

```text
live watcher filesystem/index PASS nhưng graph publication E2E chưa chứng minh
schema tests relation chưa đủ semantics
FULLTEXT chưa có bottleneck evidence
cursor/cache chưa có requirement
embedding/LLM chưa được phê duyệt
cross-language parser/index path chưa có real evidence
```

### BLOCKED

```text
stale/ambiguous edge trả như current/resolved
cross-project candidate leak
HTTP/CLI khác domain result
search mutation làm thay đổi index
LLM tạo relation/path
cache bỏ qua revision hoặc authorization
watcher test chỉ assert enqueue nhưng claim graph publication PASS
secret xuất hiện trong log/artifact
```

## 9. Deliverables

Phase 4 được triển khai theo từng revision, không gom tất cả vào một commit:

```text
docs/search-code/phase-4/README.md

docs/search-code/phase-4/plan-live-graph.md
  -> Workstream A implementation plan

docs/search-code/phase-4/plan-tests-relation.md
  -> schema/evidence decision trước khi code

docs/search-code/phase-4/plan-scale.md
  -> benchmark/query-plan decision

docs/search-code/phase-4/revision-1-rp.md
  -> live graph implementation report

docs/search-code/phase-4/revision-2-rp.md
  -> tests relation acceptance hoặc deferred decision

docs/search-code/phase-4/revision-3-rp.md
  -> scale/pagination/cache decision

docs/search-code/phase-4/revision-4-rp.md
  -> optional semantic/cross-language decision

docs/search-code/phase-4/REPORT.md
  -> final acceptance matrix và release decision
```

Mỗi report phải ghi rõ commit, test command, database/runtime evidence, ignored test và capability status. Không dùng report mô tả thay cho test/evidence.

## 10. Thứ tự triển khai đề xuất

```text
1. Freeze Phase 3 contract và tạo baseline commit/branch riêng cho Phase 4.
2. Audit watcher -> job -> worker -> reconciliation -> publication bằng code và schema thật.
3. Viết plan-live-graph.md, sau đó implement E2E fixture/harness.
4. Chạy local regression và remote CI; chỉ claim live graph PASS khi publication N -> N+1 được assert.
5. Audit code_index_tests schema/rows và viết plan-tests-relation.md.
6. Implement tests relation hoặc chốt DEFERRED có evidence.
7. Mở rộng benchmark; ghi query-plan/SLO decision trước FULLTEXT.
8. Chỉ thêm cursor/cache nếu requirement/degradation trigger tồn tại.
9. Chỉ mở embedding/LLM/cross-language theo proposal và privacy/production evidence riêng.
10. Chạy remote CI trên từng release commit.
11. Viết REPORT.md với PASS/PARTIAL/DEFERRED/BLOCKED tách biệt.
```

## 11. Quyết định khởi động Phase 4

Phase 4 được phép khởi động vì:

```text
Phase 3 bounded product release: PASS
Remote GitHub Actions runtime: PASS
Search/graph source of truth: ForgeRust Code Index/Code Graph thật
```

Bước code đầu tiên không phải thêm LLM/FULLTEXT. Bước đầu tiên là tạo E2E evidence cho live graph publication và audit schema tests relation. Nếu evidence không đủ, kết luận `DEFERRED` là kết quả hợp lệ và không phải failure.
