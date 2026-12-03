# Giai đoạn 4 — Revision 5
## Hướng dẫn chỉnh sửa sau báo cáo Revision 4

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-4.md`, `revision-4-rp.md`, `tests-relation-schema-audit.md`.
>
> Kết luận R4: **Live graph modify/delete PASS**, **remote CI đúng Phase 4 SHA PASS**, **rename graph publication DEFERRED**, **tests relation semantics DEFERRED**. Revision 4 đạt `PARTIAL theo verified scope` vì hai capability deferred có lý do kỹ thuật rõ ràng.

## 1. Đánh giá Revision 4

### Đã đủ evidence

R4 đã đóng và xác minh:

```text
FileService parent-directory boundary
watcher filesystem/index flow
live graph modify target
live graph delete target
checksum/current publication filtering
CLI/HTTP parity regression
remote GitHub Actions đúng Phase 4 SHA
```

Remote evidence hợp lệ:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
MariaDB readiness: PASS
validation/fmt/check/test: PASS
```

Không cần chạy lại modify/delete chỉ để đổi tên revision. Mọi thay đổi tiếp theo phải giữ regression của hai case này.

### Các capability vẫn deferred hợp lệ

```text
Live graph rename publication: DEFERRED
Tests relation semantics: DEFERRED
```

Đây không phải lỗi của bounded modify/delete workstream. Không được ép hai capability này thành PASS bằng cách dùng evidence filesystem hoặc FK/schema đơn thuần.

## 2. P0 — Chốt Workstream A theo verified scope

Nếu mục tiêu của Phase 4 là live graph mutation cơ bản, R5 có thể chốt:

```text
Workstream A modify/delete: PASS
Remote CI release gate: PASS
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
```

Không cần mở thêm code trong modify/delete. Giữ các invariant:

```text
mutation -> durable job -> worker -> reconciliation -> publication -> search
checksum/version evidence thật
stale/deleted target không trả như resolved/current
project scope không leak
```

### Regression bắt buộc

Mọi commit sau R4 phải giữ:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Remote CI chỉ cần chạy lại khi có commit code/workflow mới; không cần tạo run mới cho tài liệu thuần túy nếu path filter không kích hoạt workflow.

## 3. P1 — Quyết định rename graph publication

R4 đã xác minh contract hiện tại phát ra old/new filesystem event riêng và chưa có atomic graph rename semantics. Vì vậy mặc định R5 phải giữ:

```text
filesystem rename regression: PASS
rename graph publication: DEFERRED
```

### Chỉ mở Case C khi có requirement

Trước khi code rename, phải có một trong các trigger:

```text
product requirement cần rename graph current ngay lập tức;
production workflow phụ thuộc path rename;
issue/repro chứng minh old/new edge gây sai kết quả;
```

Nếu chưa có trigger, không viết thêm test chỉ để lấp bảng acceptance.

### Nếu được mở lại

Tạo plan riêng, không gộp vào tests relation:

```text
docs/search-code/giai-doan-4/plan-rename-graph.md
```

Plan phải xác định:

```text
old/new job semantics
atomic hay eventual rename contract
old path tombstone/hard-delete behavior
new path checksum/version
publication ordering
failure/retry/recovery
search behavior trong khoảng chuyển tiếp
CLI/HTTP response contract
```

Case C chỉ PASS khi old path không còn current, new path current có checksum/version thật và publication/search evidence được assert end-to-end.

## 4. P1 — Tests relation tiếp tục DEFERRED

Schema audit R4 không có evidence mới để mở tests relation:

```text
test_file_id -> code_index_files.id: PASS audit
source_file_id -> code_index_files.id: PASS audit
project scope: PASS audit
resolution/publication/version/checksum: chưa có
RelatedResult/API/CLI mapping: chưa có
```

Không thực hiện:

```text
không thêm `tests` vào relation filter mặc định;
không thêm SQL related cho code_index_tests dựa trên FK;
không tạo publication/version/checksum giả;
không dùng filename/symbol matching thay authoritative edge;
không đưa test relation vào authorization hoặc exact current result.
```

### Chỉ mở khi product bắt buộc

Nếu có requirement tests relation, trước tiên viết:

```text
docs/search-code/giai-doan-4/plan-tests-relation.md
```

Plan phải bao gồm:

```text
authoritative source of truth
direction test -> source hoặc source -> test
resolution_status/reason
index_version/graph_version/publication guard
source/test checksum snapshot
stale/delete behavior
RelatedResult shape
CLI/HTTP parity
project authorization/isolation
migration/backfill/rollback strategy
```

Chỉ sau khi contract được duyệt mới thêm migration hoặc response mapping.

## 5. P1 — Kiểm tra documentation và scope boundary

R4 report đã ghi chính xác các status riêng. R5 không được sửa thành một status mơ hồ như `Full Phase 4 PASS`.

Report tiếp theo phải giữ ba lớp:

```text
Verified live graph mutation: PASS
Deferred capability: rename/tests relation
Infrastructure evidence: remote CI PASS theo đúng SHA
```

Nếu tạo report tổng kết, dùng các nhãn:

```text
PASS theo verified scope
PARTIAL vì capability deferred
DEFERRED có reason kỹ thuật
```

Không gọi `filesystem rename PASS` là `graph rename PASS`. Không gọi `tests relation direction audit PASS` là `tests relation semantics PASS`.

## 6. P2 — Chuyển sang workstream kế tiếp chỉ khi có trigger

Sau R4, các hướng tiếp theo độc lập với nhau:

### Option A — Chốt live graph mutation

Phù hợp khi product chỉ cần modify/delete. Deliverable:

```text
final report Workstream A
release note theo verified scope
không thêm code
```

### Option B — Rename graph publication

Chỉ mở khi có requirement/repro. Deliverable:

```text
plan-rename-graph.md
Case C E2E
publication/failure/retry evidence
```

### Option C — Tests relation contract

Chỉ mở khi product cần test-to-source navigation/search. Deliverable:

```text
plan-tests-relation.md
schema/migration contract
real fixture
RelatedResult/API/CLI integration
```

### Option D — Scale benchmark

Có thể mở độc lập nếu cần đánh giá production performance:

```text
p50/p95/p99
query plan
bounded concurrency
FULLTEXT decision
```

Không triển khai A/B/C/D cùng một commit nếu không cần; mỗi workstream phải giữ evidence và acceptance riêng.

## 7. Remote CI policy cho R5

R4 đã có remote run thật, nên status hiện tại là:

```text
Remote CI đúng Phase 4 SHA: PASS
```

Nếu code mới được thêm:

```text
1. Commit đúng branch.
2. Push branch.
3. Xác nhận `headSha` trùng commit.
4. Theo dõi run tới completed.
5. Ghi run ID/URL/conclusion.
```

Nếu chỉ sửa tài liệu không kích hoạt path filter, không được tạo claim mới rằng code đã chạy remote. Ghi rõ remote evidence kế thừa từ commit code gần nhất nếu cần.

Không đưa token hoặc credential vào source/report.

## 8. Acceptance matrix R5

| Capability | R4 status | R5 default decision | Mở lại khi |
|---|---|---|---|
| Watcher filesystem/index | PASS | Giữ PASS | Regression fail |
| Live graph modify | PASS | Giữ PASS | Regression fail |
| Live graph delete | PASS | Giữ PASS | Regression fail |
| Live graph rename | DEFERRED | Giữ DEFERRED | Requirement/repro + plan |
| Tests relation direction | PASS audit | Giữ PASS audit | Schema thay đổi cần audit lại |
| Tests relation semantics | DEFERRED | Giữ DEFERRED | Authoritative contract |
| CLI/HTTP parity | PASS | Giữ PASS | Contract change |
| Candidate/publication/stale policy | PASS | Giữ PASS | Regression |
| Remote CI đúng Phase 4 SHA | PASS | Giữ PASS | Code/workflow commit mới |

## 9. Release decision rules

### R5 PASS theo verified scope

Có thể ghi:

```text
Live graph modify/delete: PASS
Remote CI đúng Phase 4 SHA: PASS
Rename graph publication: DEFERRED
Tests relation semantics: DEFERRED
Phase 4 Workstream A: PASS theo verified scope
Phase 4 overall: PARTIAL nếu tính cả capability deferred
```

### Không cần tạo R5 code revision nếu

```text
không có requirement rename;
không có requirement tests relation;
modify/delete đã đáp ứng product need;
remote run đúng SHA đã PASS;
```

Trong trường hợp đó, R5 nên là release-closure/documentation report thay vì thêm code.

### BLOCKED

```text
modify/delete regression fail;
remote evidence trỏ sai SHA;
current graph trả target đã delete;
project/candidate leak;
secret trong diagnostic;
report gọi toàn bộ Phase 4 PASS dù rename/tests relation vẫn deferred.
```

## 10. Thứ tự thực hiện R5

```text
1. Không sửa modify/delete code đã PASS.
2. Xác định product có thật sự cần rename graph hoặc tests relation không.
3. Nếu không có requirement, chốt Workstream A theo verified scope.
4. Nếu có requirement, tạo plan riêng cho đúng workstream.
5. Giữ tests relation DEFERRED cho đến khi contract authoritative.
6. Chạy regression khi có code thay đổi.
7. Chỉ chạy remote CI mới khi có commit code/workflow mới.
8. Viết report R5/closure với status tách biệt.
```

## 11. Kết luận

R4 đã đạt mốc ổn định:

```text
modify target -> graph publication mới: PASS
delete target -> current graph loại target: PASS
remote CI đúng commit: PASS
rename graph publication: DEFERRED
 tests relation semantics: DEFERRED
```

R5 không nên kéo dài bằng cách thêm code không có trigger. Nếu product chưa yêu cầu rename hoặc tests relation, có thể chốt Phase 4 Workstream A và chuyển sang workstream khác như scale benchmark hoặc MCP adapter read-only, vẫn giữ deterministic Code Index/Code Graph làm source of truth.
