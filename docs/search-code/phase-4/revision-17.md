# Giai đoạn 4 — Revision 17
## Hướng dẫn code tiếp sau báo cáo Revision 16

> Ngày: 2026-12-02
>
> Phạm vi: chẩn đoán runtime và sửa các blocker khiến worker không tạo `code_index_tests` dù R16 đã thêm pending evidence/deferred resolver.
>
> R16 đã triển khai migration và helper nhưng live worker vẫn không quan sát được relation. R17 phải phân biệt chính xác lỗi migration, job lifecycle, parser, transaction hoặc resolver; không thêm helper mù và không bỏ `#[ignore]` trước khi runtime evidence đầy đủ.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R16

R16 đã có implementation:

```text
code_index_tests.source_file_id nullable
code_index_tests.target_path_hint
pending index theo project/path
unresolved row khi source chưa index
resolve_pending_test_relations khi source path được index
ON DUPLICATE KEY UPDATE trong resolved path
```

Nhưng report runtime ghi:

```text
live worker initial relation creation: DEFERRED
worker test relation mutation: DEFERRED
```

R17 không được gọi các helper trên là runtime PASS. Trước hết phải chứng minh từng stage bằng database evidence.

## 2. Blocker cần xác minh từ code hiện tại

### 2.1. `ON DUPLICATE KEY UPDATE` chưa chắc có tác dụng

Schema gốc `code_index_tests` chỉ có primary key `id`; R16 migration chỉ thêm cột/index pending, chưa thêm unique key cho logical relation. Vì vậy câu lệnh:

```sql
INSERT ... ON DUPLICATE KEY UPDATE ...
```

không conflict theo `project_id + test_file_id + source_file_id + test_name`; mỗi retry có thể tạo row mới.

R17 phải:

```text
đọc schema/database thật
xác định logical identity
thêm unique index migration nếu contract cho phép
hoặc dùng transaction-safe SELECT/UPDATE/INSERT
thêm up/down đối xứng
```

Không claim idempotent PASS chỉ dựa trên câu SQL có chữ `ON DUPLICATE KEY UPDATE`.

### 2.2. Pending row có thể bị tạo nhưng test chỉ tìm resolved row

Live harness hiện chỉ query:

```sql
WHERE test_file_id=? AND source_file_id=?
```

Nếu relation đang `unresolved` với `source_file_id IS NULL`, test sẽ báo “không tạo relation” dù evidence đã được persist. R17 phải tách polling stages:

```text
A. test file row
B. source file row
C. pending code_index_tests row với target_path_hint
D. resolved row sau source trigger
E. publication/current search result
```

Diagnostic phải ghi status/reason/target hint, không ghi secret hoặc full source.

### 2.3. Worker job có thể skip trước khi gọi `replace_file`

`index_worker::process_once` có các nhánh:

```text
unsupported path -> skip
excluded path -> skip
checksum superseded -> skip
checksum unchanged -> skip
read/parse/index error -> failed
```

R17 phải poll `code_index_jobs` theo `project_id + path` và ghi:

```text
event_type
status
attempts
error_message đã redact
source_checksum
```

Nếu worker failed, sửa nguyên nhân production; không sửa assertion để bỏ qua failure.

### 2.4. `run_until_idle` chỉ chạy reconciliation khi queue rỗng

Cần xác minh worker runtime có thực sự gọi:

```text
process_once
-> queue empty
-> process_reconciliation_once
-> publish_claim
```

File row có mặt không đủ chứng minh graph/publication đã current. R17 phải poll cả:

```text
code_graph_reconciliation_jobs
code_index_metadata
code_index_tests
```

## 3. R17 diagnostic protocol

Trước khi sửa production logic, mở rộng live test hoặc helper test-only để thu thập bounded evidence:

```text
project_id
relative path
job id/event/status/attempts
file id/checksum
pending relation id/status/reason/target_path_hint
resolved relation source_file_id/checksum/index_version/graph_version
metadata status/index_version/graph_index_version/graph_version
reconciliation job id/status/error
```

Không ghi:

```text
DATABASE_URL
credential URI
JWT/token/password
full source content
```

Timeout message phải chỉ ra stage đầu tiên chưa đạt:

```text
worker job failed
worker job skipped
file row missing
pending relation missing
source trigger missing
reconciliation pending/failed
resolved relation missing
publication stale
```

Không dùng sleep cố định để kết luận; dùng bounded polling như các test worker hiện có.

## 4. Kiểm tra migration/runtime database

### 4.1. Migration version

Xác minh database test đang dùng đã chạy cả:

```text
20261202000100_add_tests_relation_evidence
20261202000200_add_test_target_evidence
```

Kiểm tra bằng schema metadata, không log connection secret:

```sql
SHOW COLUMNS FROM code_index_tests;
SHOW INDEX FROM code_index_tests;
```

Test harness phải fail rõ ràng nếu thiếu `target_path_hint` thay vì nuốt lỗi hoặc coi timeout là resolver bug.

### 4.2. Unique identity migration

Nếu logical identity là:

```text
(project_id, test_file_id, source_file_id, test_name)
```

thì source nullable pending row không thể dùng cùng unique key với resolved row một cách đơn giản trong mọi MariaDB behavior. Chọn contract rõ:

```text
pending identity: (project_id, test_file_id, test_name, target_path_hint)
resolved identity: (project_id, test_file_id, source_file_id, test_name)
```

hoặc dùng một row identity ổn định và update row pending sang resolved.

Ưu tiên một row identity ổn định để tránh duplicate transition:

```text
project_id + test_file_id + test_name + target_path_hint
```

Nếu test có nhiều candidate cùng tên/hint, schema và resolver phải xử lý ambiguity rõ ràng; không silently merge sai relation.

Migration phải có:

```text
up.sql
 down.sql
existing duplicate audit/cleanup policy
project scope
FK behavior phù hợp source_file_id nullable
```

Không xóa duplicate tùy tiện trong production database mà không có migration policy.

## 5. Sửa production path theo evidence

### 5.1. Pending relation insertion

Trong `replace_file`:

```text
parse TestCandidate
validate target_hint non-empty/relative/project-scoped
upsert một pending evidence row
```

Pending row phải có:

```text
test_file_id
test_name
target_path_hint
test_sha256_snapshot
resolution_status='unresolved'
resolution_reason='target_not_indexed'
```

Không set `resolved` khi `source_file_id` chưa tồn tại.

### 5.2. Source-triggered resolution

Khi source file commit:

```text
lock project revision
find pending rows WHERE project_id=? AND target_path_hint=?
verify source file belongs to same project
update same row source_file_id/checksum/status
mark relation evidence version pending publication
facts_changed once for effective changes
commit
```

Nếu source path không tồn tại, giữ `unresolved`; nếu nhiều source row cùng path do schema inconsistency, fail safe/ambiguous, không chọn first row.

### 5.3. Test re-index

Khi test file đổi:

```text
old test relation stale/non-current
persist new candidate evidence
resolve exact existing source if available
update same logical row
```

Không để fast path checksum unchanged bỏ qua pending relation resolution nếu row còn unresolved và source đã tồn tại.

### 5.4. Delete

Giữ endpoint delete contract hiện có:

```text
invalidate test rows trước hard-delete projection
pending/resolved rows không được current tới endpoint deleted
retry delete idempotent
```

## 6. Sửa `graph_reconciliation.rs` chỉ khi runtime evidence cần

R16 resolver được gọi ở source indexing. R17 trước hết xác minh source indexing có đi qua `replace_file` và `resolve_pending_test_relations` hay không.

Chỉ thêm reconciliation branch nếu production contract yêu cầu deferred resolution sau worker commit. Nếu thêm:

```text
read persisted target evidence
exact project/path resolution
0 -> unresolved
1 -> resolved
>1 -> ambiguous + candidate evidence
```

Không parse lại filesystem, không đọc source ngoài FileService/index contract, không resolve bằng basename/symbol name.

`code_index_tests` publication phải đồng bộ với `index_version` và graph metadata; search current guard không được nới.

## 7. Live worker test plan

### Case A — Diagnostic initial creation

Không direct INSERT `code_index_tests`.

```text
1. create project/root
2. start real worker
3. write source/test fixture via FileService
4. wait each job terminal status
5. wait file rows
6. inspect pending row if present
7. wait source-trigger resolution
8. wait publication metadata
9. search relation=tests
```

Fixture vẫn dùng attribute thật:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

### Case B — Controlled ordering

Không phụ thuộc timing ngẫu nhiên. Tạo test cho cả:

```text
source indexed before test
 test indexed before source
```

Nếu watcher không cho kiểm soát thứ tự, gọi production queue/index boundary theo convention test hiện có để tạo controlled jobs; không chèn relation SQL.

### Case C — Idempotent re-index

```text
re-index cùng checksum hoặc retry cùng job
SELECT logical relation rows
assert exactly one logical relation
```

Ghi rõ nếu failure injection chưa có thì retry atomicity vẫn `PARTIAL`; duplicate prevention happy path phải PASS.

### Case D — Mutation

Chỉ bỏ `#[ignore]` sau khi Case A và diagnostics PASS. Sau đó kiểm tra:

```text
modify test -> snapshot/status/publication
modify source -> snapshot/status/publication
 delete test/source -> no current relation
```

Nếu Case A vẫn pending, giữ ignored và report root cause chính xác.

## 8. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Migration-specific validation phải ghi rõ:

```text
migration applied
schema/index verified
rollback verified nếu có isolated database
```

Thiếu isolated database thì ghi `ignored`, không gọi migration PASS toàn diện.

## 9. Acceptance R17

### PASS

```text
migrations runtime đúng schema
worker jobs source/test completed hoặc skip reason hợp lệ
pending evidence observable khi source chưa có
source-trigger resolve cùng row thành resolved
không duplicate logical relation
checksums/index/publication current
source-before-test và test-before-source đúng contract
project isolation PASS
search relation=tests PASS
```

### PARTIAL/DEFERRED

```text
parser target hint: PASS
search fixture semantics: PASS
pending persistence: PASS nhưng source trigger chưa chạy
initial worker relation: DEFERRED nếu job failed/skip hoặc pending unresolved
mutation propagation: DEFERRED nếu initial creation chưa PASS
retry atomicity: PARTIAL nếu chưa có failure injection
```

### BLOCKED

```text
ON DUPLICATE không có unique/identity nhưng claim idempotent PASS
direct INSERT relation trong live test
worker job failed nhưng test chỉ poll file row
pending row tồn tại nhưng bị claim relation missing
source trigger resolve sai project/path
stale/deleted relation trả current
migration schema thực tế khác code assumptions
MCP bị trộn vào R17
secret xuất hiện trong diagnostic
```

## 10. Thứ tự code R17

```text
1. Bổ sung bounded stage diagnostics vào live harness.
2. Xác minh migration/schema/index trên database test.
3. Xác định và sửa logical relation identity/idempotency.
4. Sửa pending/source-trigger path theo stage evidence.
5. Thêm controlled source-before-test/test-before-source tests.
6. Thêm duplicate/re-index assertion.
7. Chỉ sau initial PASS mới bật modify/delete live test.
8. Chạy targeted + full validation.
9. Commit scope R17 riêng, không trộn MCP.
10. Push branch riêng và xác nhận remote CI đúng SHA.
11. Viết `revision-17-rp.md` bằng evidence thật.
```

## 11. Kết luận

R16 đã thêm deferred resolver nhưng chưa chứng minh worker runtime. R17 phải biến timeout mơ hồ thành stage evidence và sửa blocker thật:

```text
job status
 -> file projection
 -> pending evidence
 -> exact source trigger
 -> stable relation identity
 -> publication
 -> search
```

Không tiếp tục thêm abstraction khi chưa biết stage nào fail. Không bỏ `#[ignore]`, không direct relation INSERT và không mở MCP.
