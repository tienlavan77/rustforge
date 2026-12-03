# Giai đoạn 4 — Revision 1
## Kế hoạch triển khai Live Graph Revision và Tests Relation Semantics

> Ngày lập kế hoạch: 2026-12-02
>
> Phạm vi: chỉ triển khai Workstream 1 và Workstream 2 của Phase 4.
>
> Tiền đề: Phase 3 bounded product release và remote GitHub Actions runtime đã PASS. Phase 2 đã có evidence cho watcher filesystem/index flow, nhưng live graph publication sau mutation và tests relation semantics vẫn là `DEFERRED`.

## 1. Mục tiêu Revision 1

Revision 1 phải xác minh bằng code, database row và runtime thật của ForgeRust:

```text
A. Live graph revision:
source mutation
  -> watcher event
  -> durable code_index_jobs row
  -> worker claim/heartbeat/complete
  -> source/symbol/relation index update
  -> graph reconciliation
  -> graph publication N -> N+1
  -> HTTP/CLI search đọc revision mới
  -> stale revision/edge cũ bị loại khỏi exact result

B. Tests relation semantics:
code_index_tests schema/row direction
  -> publication/version semantics
  -> stale/delete behavior
  -> RelatedResult mapping
  -> project isolation
  -> CLI/HTTP parity nếu relation được expose
```

Không được coi các trạng thái sau là tương đương:

```text
watcher enqueue != worker indexed
worker indexed != graph reconciled
graph reconciled != graph publication current
job completed != search trả relation mới
```

## 2. Bằng chứng hiện có cần giữ nguyên

### 2.1. Watcher/worker đã có evidence

Đối chiếu các file thật trước khi sửa:

```text
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
tests/worker_watcher.rs
```

Evidence hiện tại trong `tests/worker_watcher.rs`:

```text
create/modify/delete
checksum race
rename
worker subprocess lifecycle
```

Phần này chỉ được dùng để xác nhận filesystem/index flow. Không dùng nó để tuyên bố live graph publication đã PASS.

### 2.2. Graph/search source of truth

Đối chiếu:

```text
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/search_repository.rs
src/modules/tools/code_search.rs
migrations/*code_index*
tests/search_code.rs
tests/search_api.rs
```

Các field evidence phải lấy từ row thật, tối thiểu:

```text
project_id
source_file_id/target_file_id hoặc source/target symbol key
source_sha256/target_sha256
index_version
graph_version hoặc graph_index_version
resolver_version
resolution_status
resolution_reason
published/current status
```

## 3. Workstream A — Live Graph Revision E2E

### 3.1. Audit trước khi code

Đọc và lập bảng flow hiện tại:

| Stage | Code path cần xác minh | Evidence cần lấy |
|---|---|---|
| Filesystem event | `SourceWatcher::run` | event/path/filter |
| Durable enqueue | `IndexJobQueue::enqueue` | job row/project/path/status |
| Claim/lease | `claim_next` | processing/lease/heartbeat |
| Parse/index | worker/index service | file/symbol/import rows |
| Reconcile | `graph_reconciliation` | candidate/edge/publication rows |
| Publish | publication metadata | current graph/index version |
| Search read | `SearchRepository`/`CodeSearchTool` | response checksum/version/status |

Không sửa behavior trong bước audit. Nếu flow không nối trực tiếp từ worker tới reconciliation, phải ghi gap cụ thể trước khi implement.

### 3.2. Fixture project và database

Tạo fixture project Rust tối thiểu, project-scoped và disposable:

```text
src/main.rs hoặc src/source.rs
src/target.rs
```

Quan hệ phải là relation mà parser/resolver hiện tại thật sự hỗ trợ, ví dụ resolved import đã có evidence. Không tạo relation chỉ bằng tên symbol nếu resolver không có evidence.

Fixture phải ghi lại:

```text
project_id
relative paths
initial file checksum
initial index_version
initial graph_version/graph_index_version
initial edge_id/resolution_status
```

Không dùng database production. Test phải tự tạo và cleanup fixture rows/temporary source tree theo convention test hiện có.

### 3.3. Kịch bản mutation bắt buộc

#### Case A — Modify relation target

```text
1. Index source/target fixture ban đầu.
2. Chờ/assert source file và resolved graph edge current.
3. Ghi old target checksum và old publication version.
4. Modify target Rust source.
5. Chờ watcher enqueue đúng project/path.
6. Chờ worker claim và complete job.
7. Assert target checksum mới trong index.
8. Assert reconciliation/publication version tăng.
9. Gọi CodeSearchTool hoặc HTTP/CLI search.
10. Assert response có checksum/version mới.
11. Assert old edge không còn được trả như current.
```

#### Case B — Delete relation target

```text
1. Bắt đầu từ fixture có resolved current edge.
2. Delete target file.
3. Assert delete job/project/path đúng.
4. Assert worker xử lý delete thành công hoặc status transition theo contract thật.
5. Assert target row/edge cũ không còn current.
6. Assert search không trả target deleted như resolved/current.
7. Nếu hệ thống giữ tombstone/candidate, kiểm tra status/reason thật thay vì giả định row bị xóa.
```

#### Case C — Rename target

Chỉ thêm nếu watcher/worker contract hiện tại đã hỗ trợ rename ổn định:

```text
old path checksum/version
-> rename event/job
-> new path indexed
-> old path stale/deleted
-> graph target snapshot được reconcile
```

Nếu rename không đủ ổn định, giữ riêng là `DEFERRED`, không làm fail Case A/B.

### 3.4. Await/poll policy

Test không được dùng sleep cố định để kết luận thành công. Dùng bounded polling với timeout rõ ràng:

```text
job status: pending -> processing -> completed/failed
checksum/index row xuất hiện
publication version thay đổi
search response phản ánh version mới
```

Mỗi timeout phải in evidence an toàn:

```text
project_id
relative path
job id/status
expected version
observed version
```

Không in:

```text
DATABASE_URL
JWT secret
password/token
full source content
```

### 3.5. Acceptance Workstream A

Chỉ đánh dấu `PASS` khi toàn bộ chain sau được assert trong cùng E2E test:

```text
mutation detected
job persisted
worker claimed/completed
new checksum persisted
index version changed hoặc được xác nhận current theo contract
reconciliation executed
graph publication N -> N+1
API/CLI/search đọc revision mới
old stale edge/result bị loại
```

Nếu chỉ đạt:

```text
watcher -> job -> worker/index
```

thì kết luận là:

```text
Watcher filesystem/index flow: PASS
Live graph publication revision: DEFERRED/PARTIAL
```

## 4. Workstream B — Tests Relation Semantics

### 4.1. Schema audit bắt buộc

Đọc migration và model thật để trả lời trước khi viết test:

```text
code_index_tests.test_file_id trỏ tới test file hay source file?
code_index_tests.source_file_id trỏ tới file nào?
Có project_id trực tiếp hoặc qua file FK?
Có source/target checksum không?
Có index_version/graph_version/publication status không?
Có resolution_status/reason không?
SearchRepository đang đọc chiều nào?
RelatedResult cần biểu diễn test -> source hay source -> test?
```

Deliverable audit là bảng mapping:

| Field/contract | Nguồn thật | Đã xác minh? | Ghi chú |
|---|---|---|---|
| Test file identity | migration/model/row | Có/Không | |
| Source file identity | migration/model/row | Có/Không | |
| Direction | row + repository | Có/Không | |
| Project scope | FK/query | Có/Không | |
| Publication/current | metadata/query | Có/Không | |
| Version/checksum | row/query | Có/Không | |
| RelatedResult mapping | tool/API contract | Có/Không | |

Không được điền `Có` từ tên cột; phải có migration/query/fixture evidence.

### 4.2. Quyết định semantics

Có hai kết quả hợp lệ:

#### Option A — Implement PASS

Chỉ chọn khi có đủ:

```text
authoritative direction
real database fixture rows
project isolation
current/publication/version guard
resolved/stale/delete behavior
stable RelatedResult mapping
CLI/HTTP parity nếu expose relation
```

#### Option B — Giữ DEFERRED

Chọn khi một trong các điều kiện trên chưa có. Report phải ghi:

```text
thiếu field/semantics nào
đang nằm ở migration/model/repository nào
vì sao không thể suy ra direction
migration/design cần gì nếu product bắt buộc
```

Không tạo mock row hoặc đổi status thành `resolved` để ép PASS.

### 4.3. Fixture tests nếu semantics đủ

Nếu schema đủ evidence, thêm fixture relation thật:

```text
project A:
  tests/auth_register_test.rs
  src/auth/handler.rs

project B:
  tests/auth_register_test.rs
```

Kiểm tra:

```text
source project A chỉ thấy test project A
project B không bị leak
current relation trả đúng direction
stale/deleted test không trả như current
same path/name khác project vẫn tách biệt
ordering ổn định theo contract
CLI/HTTP trả cùng domain relation
```

Tên file/symbol giống nhau không đủ để coi là relation. Relation phải đến từ row/index/parser/reconciliation evidence thật.

## 5. Code/test locations dự kiến

Chỉ sửa sau khi audit xác nhận đúng boundary:

```text
src/worker/*
src/worker/file_watcher.rs
src/modules/code_index/job_queue.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/search_repository.rs
src/modules/tools/code_search.rs
tests/worker_watcher.rs
tests/search_code.rs
tests/search_api.rs
migrations/*code_index*
```

Ưu tiên:

```text
1. test/harness và fixture
2. bug fix tối thiểu nếu flow thật bị đứt
3. repository/response mapping chỉ khi schema semantics PASS
4. không refactor ngoài phạm vi evidence
```

## 6. Validation gates

### Local gates

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

### Remote gate

Sau khi code/test thay đổi:

```text
push branch Phase 4 riêng
chờ push-triggered GitHub Actions run
xác nhận MariaDB readiness
xác nhận validation exit 0
xác nhận run ID/URL/log
```

Không chuyển Phase 4 capability thành PASS chỉ bằng local test hoặc YAML review.

## 7. Evidence report bắt buộc

Tạo report sau implementation:

```text
docs/search-code/giai-doan-4/revision-1-rp.md
```

Report phải có:

```text
commit/branch
fixture và project_id (không lộ secret)
job status transitions
old/new checksum
old/new index/graph/publication version
resolution_status/reason
API/CLI output evidence
local test commands
remote run ID/URL
ignored/failing tests
PASS/PARTIAL/DEFERRED decision
```

Nếu cần tách schema audit:

```text
docs/search-code/giai-doan-4/tests-relation-schema-audit.md
```

## 8. Release decision dự kiến

### PASS

```text
Live graph revision E2E: PASS
Tests relation semantics: PASS
```

Chỉ hợp lệ khi có evidence row/runtime đầy đủ.

### PARTIAL/DEFERRED

```text
Watcher filesystem/index flow: PASS
Live graph publication N -> N+1: DEFERRED/PARTIAL
Tests relation semantics: DEFERRED vì thiếu direction/publication/version contract
```

Đây là kết luận hợp lệ, không phải failure của bounded Phase 3.

### BLOCKED

```text
old stale edge trả như current
cross-project test relation leak
job complete nhưng graph version không xác minh được và test vẫn claim PASS
API/CLI relation khác nhau
ambiguous relation bị trả resolved
secret xuất hiện trong log/artifact
```

## 9. Thứ tự thực hiện

```text
1. Audit code path watcher -> worker -> reconciliation -> search.
2. Audit migration/model code_index_tests.
3. Chốt fixture và disposable database convention.
4. Viết E2E test cho modify trước.
5. Viết E2E test cho delete; rename chỉ khi contract ổn định.
6. Chạy test và thu thập old/new checksum/version/job evidence.
7. Nếu tests relation semantics đủ, viết fixture và parity test.
8. Nếu chưa đủ, tạo schema audit + quyết định DEFERRED có lý do.
9. Chạy local regression.
10. Push branch Phase 4 và xác nhận remote CI.
11. Viết `revision-1-rp.md` bằng evidence thật.
```

## 10. Kết luận

Revision 1 tập trung vào hai gap kỹ thuật có thể kiểm tra trực tiếp trên ForgeRust:

```text
1. Live graph publication sau watcher mutation.
2. Tests relation semantics dựa trên schema/row thật.
```

Không mở FULLTEXT, cursor/cache, embedding, LLM hoặc cross-language semantic trong revision này. Nếu một capability chưa đủ evidence, giữ `DEFERRED` trung thực thay vì suy đoán hoặc tạo dữ liệu giả.
