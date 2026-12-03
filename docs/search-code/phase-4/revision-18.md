# Giai đoạn 4 — Revision 18
## Hướng dẫn code tiếp sau báo cáo Revision 17

> Ngày: 2026-12-02
>
> Phạm vi: **đóng một vertical slice runtime tối thiểu cho worker initial tests relation**, thay vì tiếp tục thêm migration/helper khi chưa biết worker đang dừng ở stage nào.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Vì sao gap lặp lại

R15–R17 đã lần lượt bổ sung:

```text
parser target hint
pending evidence
source-trigger resolver
unique logical identity
idempotent upsert
migration/schema diagnostics
```

Nhưng acceptance vẫn là:

```text
Worker initial relation creation: DEFERRED
Source-trigger resolution runtime: DEFERRED
Live worker tests-relation mutation: DEFERRED
```

Nguyên nhân của việc lặp lại là các report đang đánh giá **implementation tồn tại**, không đánh giá một execution path duy nhất bằng runtime evidence:

```text
FileService write
 -> watcher enqueue
 -> code_index_jobs terminal state
 -> index_worker process_once
 -> parser output
 -> replace_file transaction
 -> code_index_tests row
 -> reconciliation/publication
 -> search
```

R18 không được tiếp tục tạo abstraction trước khi trace được path trên. Mục tiêu R18 là một test initial creation chạy thật hoặc một failure report chỉ ra đúng stage đầu tiên bị hỏng.

## 2. Release scope R18 — thu hẹp để đóng được

Không triển khai đồng thời mọi mutation. R18 chỉ có một acceptance bắt buộc:

```text
worker indexes one Rust source file and one Rust test file
worker tự tạo một pending/resolved code_index_tests row
source-trigger hoặc direct ordered production path resolve row
search relation=tests thấy current relation sau publication
```

Các capability sau chỉ được mở sau khi acceptance trên PASS:

```text
modify test
modify source
delete test/source
retry failure injection
multi-candidate ambiguity
```

Nếu initial slice chưa PASS, report R18 phải ghi:

```text
R18 blocked at <exact stage>
không thêm revision helper mới
```

## 3. Đọc code để xác định execution path thật

R18 phải trace bằng source code, không suy luận:

```text
src/worker/file_watcher.rs
src/worker/index_worker.rs
src/modules/code_index/job_queue.rs
src/modules/code_index/file_scanner.rs
src/modules/code_index/parser_registry.rs
src/modules/code_index/parsers/rust.rs
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
tests/worker_watcher.rs
```

Tạo bảng trace trong `revision-18-rp.md`:

| Stage | Function/file | Runtime evidence | Status |
|---|---|---|---|
| File write | `FileService::write_file` | project/path/checksum | PASS/FAIL |
| Watch event | watcher handler | job id/event | PASS/FAIL |
| Job claim | `IndexJobQueue::claim_next` | status/attempts | PASS/FAIL |
| Parse | `parse_scanned_file` | parser result test count/target hint | PASS/FAIL |
| Replace | `replace_file` | file row/index version | PASS/FAIL |
| Relation | pending/resolved row | id/status/reason | PASS/FAIL |
| Reconcile | graph job/metadata | status/version | PASS/FAIL |
| Search | `relation=tests` | result/evidence | PASS/FAIL |

Không được ghi `PASS` cho stage chỉ vì function tồn tại.

## 4. Sửa live test trước: biến timeout thành failure stage

Thay test ignored hiện tại bằng một harness chẩn đoán có bounded polling. Trong `tests/worker_watcher.rs`:

### 4.1. Fixture tối thiểu

Dùng source fixture chắc chắn parser Rust nhận:

```rust
pub fn register() {}
```

và test fixture:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

Không đặt attribute trên cùng một dòng nếu parser/span hoặc syn behavior khiến fixture khó chẩn đoán. Ghi fixture dạng nhiều dòng để loại bỏ vấn đề parser formatting.

### 4.2. Quan sát parser độc lập

Trước khi chạy worker E2E, thêm test parser/unit hoặc assertion production-boundary:

```text
parse_scanned_file("tests/auth.rs", ...)
-> ParseResult.tests.len() == 1
-> name == register_test
-> target_hint == src/auth.rs
```

Nếu assertion này fail, sửa parser/fixture trước; không điều tra watcher.

### 4.3. Quan sát từng job

Sau `FileService::write_file`, poll `code_index_jobs` theo project/path và ghi:

```text
id
event_type
status
attempts
source_checksum
```

Chờ terminal status với timeout. Các trạng thái phải phân loại:

```text
completed -> tiếp tục
skipped -> fail test với skip reason
failed -> fail test với redacted error
pending/processing timeout -> fail test nêu lease/worker issue
```

Không poll `code_index_files` vô thời hạn để che job failed/skipped.

## 5. Kiểm tra worker binary và project lifecycle

R17 phải xác minh live worker thực sự chạy đúng project:

```text
worker command có project-id đúng
worker process còn sống sau fixture writes
worker database URL/settings trỏ cùng database với test harness
worker watcher root đúng project root
```

Không ghi credential/URL. Chỉ ghi:

```text
project_id
worker pid còn sống hay không
job project_id
file project_id
```

Nếu worker process chết, capture exit status/stderr đã redact và sửa startup/runtime error. Không coi file row cũ trong database là worker PASS.

## 6. Kiểm tra parser registry và path support

Xác minh bằng code và runtime:

```text
ParserRegistry::with_supported_languages() có Rust parser
registry.supports("tests/auth.rs") == true
path không bị .forgerust exclude
path không nằm trong project excludes
```

Nếu job bị skip vì `registry.supports`, không sửa test để dùng path khác một cách tùy tiện. Sửa registry/path contract hoặc ghi fixture path được hỗ trợ theo production behavior.

## 7. Kiểm tra `replace_file` transaction và early return

R17 phải audit các nhánh sau trong `replace_file`/worker:

```text
same checksum early return
source job trước test job
pending test row insert
source-trigger update
facts_changed
transaction commit
```

Bug cần sửa trực tiếp:

### 7.1. Same-checksum early return

Nếu file row đã có cùng checksum nhưng còn pending relation:

```text
không được return trước khi pending evidence có cơ hội resolve
```

Có thể:

```text
resolve pending trước early return
hoặc
worker enqueue/reconcile riêng cho pending rows
```

Phải giữ transaction/project scope.

### 7.2. Relation insert phải observable

Sau test job, query phải thấy một trong hai trạng thái:

```text
resolved: source_file_id != NULL
unresolved: source_file_id IS NULL và target_path_hint = 'src/auth.rs'
```

Nếu không có row nào, lỗi nằm ở parser/replace/transaction hoặc job path; không phải search guard.

### 7.3. Source trigger phải thực sự được gọi

Sau source file commit, xác minh helper được gọi trên execution path thật. Nếu helper chỉ tồn tại nhưng không được gọi, nối nó ở production boundary phù hợp:

```text
replace_file(source)
 -> resolve pending rows target_path_hint = source.path
```

Không gọi helper từ test.

## 8. Chốt một production flow đơn giản cho R18

Để tránh tiếp tục bị kẹt bởi nhiều execution mode, R18 chọn flow sau làm contract:

```text
A. test job trước source job:
   replace_file(test) tạo unresolved row
   source job replace_file(source) resolve cùng row

B. source job trước test job:
   replace_file(source) tạo source row
   test job replace_file(test) resolve và upsert resolved row
```

Cả hai flow phải đi qua `index_repository`, không direct SQL trong test.

Relation row phải giữ:

```text
project_id
test_file_id
test_name
target_path_hint
test_sha256_snapshot
source_file_id
source_sha256_snapshot
resolution_status
resolution_reason
index_version
```

`graph_version` chỉ được coi current sau reconciliation/publication thật.

## 9. Reconciliation/publication không được là blocker mơ hồ

Sau relation row xuất hiện, poll:

```sql
SELECT id,status,requested_index_version,error_message
FROM code_graph_reconciliation_jobs
WHERE project_id=?
ORDER BY id DESC
LIMIT 1;
```

và:

```sql
SELECT status,index_version,graph_version,graph_index_version,resolver_version
FROM code_index_metadata
WHERE project_id=?;
```

Phân loại:

```text
relation row không có -> index lifecycle lỗi
relation row có nhưng graph job failed -> reconciliation lỗi
metadata ready/version mismatch -> publication lỗi
metadata current nhưng search không trả -> search guard/query lỗi
```

Không sửa search guard để bỏ qua publication mismatch.

## 10. Tạm thời không mở mutation acceptance

Giữ test modify/delete ở trạng thái ignored hoặc tách thành test mới cho tới khi initial test pass:

```text
initial relation creation: prerequisite
source-trigger resolution: prerequisite
modify/delete: downstream
```

Sau initial PASS, thực hiện theo thứ tự:

```text
1. modify test -> stale/new current
2. modify source -> stale/new current
3. delete test -> no current relation
4. delete source -> no current relation
```

Mỗi case phải dùng cùng stage helper, không tạo một harness khác làm mất evidence.

## 11. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher live_worker --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu test live vẫn ignored, report phải có:

```text
exact first failing stage
job id/status hoặc lack of job
observed row/status
root cause code location
next code change duy nhất
```

Không chấp nhận report chỉ ghi:

```text
relation not observed
needs more diagnostics
```

## 12. Acceptance R18

### PASS

```text
parser output có target_hint thật
watcher tạo job đúng project/path
worker job completed
replace_file tạo pending hoặc resolved row
source-trigger resolve được row nếu source đến sau
source-before-test cũng resolved
graph publication ready/current
search relation=tests trả current relation
không direct DB relation INSERT trong live test
```

### PARTIAL/DEFERRED

```text
initial relation PASS nhưng mutation chưa chạy -> mutation PARTIAL/DEFERRED
pending row PASS nhưng source-trigger chưa resolve -> initial lifecycle DEFERRED
relation row PASS nhưng publication chưa current -> search lifecycle DEFERRED
job fail/skip -> worker lifecycle BLOCKED, không phải DEFERRED mơ hồ
```

### BLOCKED

```text
không có job sau FileService write
job skipped/failed nhưng test vẫn poll file row
parser không tạo target_hint
replace_file không tạo pending/resolved row
source-trigger không nằm trên production execution path
search trả stale/deleted relation current
MCP bị trộn vào R18
secret xuất hiện trong diagnostic
```

## 13. Thứ tự code R18

```text
1. Thêm parser-boundary assertion cho target_hint.
2. Thêm stage-by-stage diagnostics cho live worker test.
3. Chạy và xác định first failing stage.
4. Sửa đúng một production blocker tại stage đó.
5. Chạy lại source-before-test và test-before-source.
6. Assert pending -> resolved transition.
7. Assert reconciliation/publication -> search.
8. Chỉ sau initial PASS mới nối modify/delete.
9. Chạy targeted/full validation.
10. Commit scope R18 riêng, không trộn MCP.
11. Push branch riêng, xác nhận remote CI đúng SHA.
12. Viết `revision-18-rp.md` bằng stage evidence.
```

## 14. Kết luận

R18 phải chấm dứt vòng lặp “helper đã thêm nhưng worker vẫn DEFERRED”. Cách làm mới là:

```text
parser assertion
 -> watcher/job evidence
 -> worker terminal state
 -> file projection
 -> pending/resolved relation
 -> source-trigger transition
 -> publication
 -> search
```

Nếu một stage fail, sửa đúng stage đó và ghi file/line. Nếu không thể đóng trong R18, phải báo cáo `BLOCKED` với root cause cụ thể, không tạo thêm revision chung chung.

MCP vẫn hoàn toàn ngoài phạm vi.
