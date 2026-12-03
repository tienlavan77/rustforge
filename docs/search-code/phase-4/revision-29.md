# Giai đoạn 4 — Revision 29
## Hướng dẫn code tiếp sau báo cáo Revision 28

> Ngày: 2026-12-03
>
> Phạm vi: **đóng toàn bộ tests-relation mutation in-process trong một vertical slice**, không tách nhỏ thêm từng case qua nhiều revision. R28 đã PASS initial relation và modify-test; R29 xử lý modify-source, delete test/source, publication/search, isolation, idempotency và regression trong cùng revision.
>
> Subprocess watcher relation vẫn là scope riêng có giới hạn kỹ thuật; R29 ghi nhận status độc lập nhưng không dùng nó để phủ nhận các acceptance in-process đã có evidence.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Trả lời nghiệm thu R28

### Đã PASS

```text
FileService fixture root/write/read
initial production relation
in-process modify-test mutation
new test checksum snapshot
source snapshot preservation
production worker/reconciliation path
```

### Chưa PASS

```text
in-process modify-source mutation
in-process delete-test mutation
in-process delete-source mutation
cross-project mutation isolation
full mutation idempotency
subprocess watcher relation mutation
```

Kết luận:

```text
R28 PASS trong scope initial + modify-test in-process.
Phase 4 overall vẫn PARTIAL.
```

R29 được phép xử lý toàn bộ các hạng mục trên trong một revision; không cần tạo thêm revision riêng cho từng mutation case.

## 2. Mục tiêu R29 — mutation matrix đầy đủ

Dùng cùng fixture và bounded production worker drain của R28:

```text
initial current relation
 -> modify test
 -> modify source
 -> delete test
 -> recreate/initial relation nếu cần
 -> delete source
 -> search/publication/isolation assertions
```

Acceptance matrix bắt buộc:

| Case | Expected |
|---|---|
| Initial relation | resolved/current, snapshots hai phía đúng |
| Modify test giữ hint | test snapshot mới, old snapshot không current |
| Modify test bỏ hint | stale/unresolved/non-current theo contract |
| Modify source | source snapshot mới hoặc relation stale rõ reason |
| Delete test | no resolved/current relation tới test |
| Delete source | no resolved/current relation tới source |
| Re-index/retry | không duplicate logical relation |
| Project B | không bị ảnh hưởng bởi mutation Project A |
| Search/API/CLI | current/stale/deleted semantics nhất quán |

Không claim full PASS nếu bỏ qua một dòng trong matrix.

## 3. Giữ một fixture, nhiều phase

Không tạo lại nhiều harness khác nhau. Dùng một disposable project fixture với helper chung:

```text
setup_tests_relation_fixture()
index_fixture_until_current()
modify_file_and_drain()
delete_file_and_drain()
read_tests_relation()
assert_no_current_tests_relation()
```

Fixture source/test:

```rust
// src/auth.rs
pub fn register() {}
```

```rust
// tests/auth.rs
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {
    assert!(true);
}
```

Mọi file operation qua `FileService`. Mọi indexing qua production worker entrypoint/process/reconciliation. Không direct SQL cho jobs, files hoặc relations.

## 4. Case A — modify test giữ authoritative hint

R28 đã PASS; chuyển thành regression bắt buộc trong full matrix:

```text
baseline relation resolved/current
write test content mới, vẫn có #[forgerust_test]
process mutation job
assert test checksum mới
assert source checksum không đổi
assert test_sha256_snapshot mới
assert source_sha256_snapshot vẫn đúng
assert old snapshot không current
assert search relation=tests không trả evidence cũ
assert graph/index publication current nếu relation resolved
```

Kiểm tra logical relation identity:

```text
relation count = 1
same test/source logical relation
không duplicate row sau re-index
```

## 5. Case B — modify test bỏ target hint

Bổ sung negative mutation để chứng minh resolver không tự đoán:

```rust
#[test]
fn register_test() {
    assert!(true);
}
```

Expected:

```text
relation stale/unresolved/non-current
hoặc row bị xóa theo contract
search không trả resolved/current
```

Không được tự resolve bằng:

```text
basename auth.rs
symbol register
path similarity
first candidate
```

Nếu production parser chỉ tạo candidate khi có hint, relation cũ phải bị stale/invalidate trong cùng re-index transaction.

## 6. Case C — modify source

Flow:

```text
baseline relation current
read old source checksum
write source content mới qua FileService với expected checksum
read-back checksum mới
process source mutation job
assert source file checksum mới
assert old source_sha256_snapshot không current
assert relation:
  - resolved với source snapshot mới, hoặc
  - stale với reason rõ
assert test snapshot không bị đổi giả
search không trả old source evidence
```

Nếu source mutation invalidates relation trước khi resolver chạy:

```text
stale trung gian không phải final PASS
chờ production reconciliation hoàn tất
```

Final state phải được assert sau publication hoặc sau contract terminal state.

## 7. Case D — delete test

Flow:

```text
baseline relation current
read test checksum
FileService::delete_file(test path, checksum)
process production delete job
assert test projection hard-deleted/current=false theo schema thật
assert relation:
  - hard-deleted/cascade, hoặc
  - stale/non-current
assert search không trả test endpoint resolved/current
```

Không ép tombstone nếu schema không có tombstone. Nếu FK cascade xóa relation, đó là expected terminal state.

Delete retry phải idempotent:

```text
retry cùng delete contract không tạo error giả hoặc relation current trở lại
```

## 8. Case E — delete source

Flow:

```text
baseline relation current
read source checksum
FileService::delete_file(source path, checksum)
process production delete job
assert source projection deleted/current=false
assert all relation tới source trong cùng project non-current/deleted
assert search không trả relation tới deleted source
```

Project scope bắt buộc:

```text
project A source delete không xóa/invalidate relation project B
```

Không dùng global path scan thiếu `project_id`.

## 9. Full mutation sequence và fixture reset

Để tránh case sau bị ảnh hưởng bởi case trước, dùng một trong hai chiến lược rõ ràng:

### Chiến lược 1 — fixture mới cho từng case

```text
setup -> baseline -> one mutation -> assert -> cleanup
```

### Chiến lược 2 — reset qua production path

```text
recreate source/test qua FileService
re-index qua production worker
assert baseline current trước case tiếp theo
```

Không reset bằng direct SQL `DELETE/INSERT code_index_tests` trong acceptance.

Khuyến nghị dùng fixture mới cho delete cases và giữ một fixture cho modify cases để giảm state coupling.

## 10. Idempotency/retry trong cùng R29

Thêm assertions:

```text
re-index test cùng bytes không duplicate
re-index source cùng bytes không duplicate
process cùng logical job theo retry contract không duplicate
modify rồi reprocess latest checksum không quay về checksum cũ
```

Nếu chưa có failure injection:

```text
happy-path re-index idempotency: PASS
retry atomicity sau partial failure: PARTIAL
```

Không gọi toàn bộ retry capability PASS chỉ vì count không duplicate trong happy path.

## 11. Project isolation trong cùng R29

Tạo Project B với fixture tương tự:

```text
Project A: src/auth.rs + tests/auth.rs
Project B: src/auth.rs + tests/auth.rs
```

Assertions:

```text
modify/delete A không đổi checksum/status/relation B
search project A không trả file/relation B
search project B vẫn current
job project_id đúng
```

Mọi repository mutation và search query phải giữ `project_id` ở seed/update/related query.

## 12. Publication/search/API/CLI parity

Sau mỗi final state terminal:

```text
process_reconciliation_once tới idle
metadata status/index/graph versions current
search() relation=tests
```

Bổ sung parity nếu fixtures/API đã có support:

```text
CLI current relation == shared search current relation
HTTP current relation == shared search current relation
stale/deleted relation bị lọc giống nhau
```

Không thêm SQL riêng vào CLI/HTTP. Dùng chung `SearchRequest/SearchResponse`.

Nếu HTTP/CLI fixture không thuận tiện trong R29, ghi parity là `DEFERRED` riêng; không hạ status của in-process domain path.

## 13. Subprocess watcher status

R28 vẫn ghi:

```text
subprocess watcher relation: DEFERRED/BLOCKED
```

R29 phải giữ status này độc lập:

```text
in-process full mutation matrix: PASS/PARTIAL
subprocess watcher relation mutation: DEFERRED/BLOCKED
```

Không dùng in-process evidence để claim subprocess PASS. Nếu muốn xử lý subprocess trong cùng R29, chỉ cần một smoke/observer rõ ràng; không để nó chặn các mutation acceptance đã chạy qua production worker entrypoint.

## 14. Acceptance R29

### PASS — full in-process mutation

```text
initial current relation
modify test giữ hint
modify test bỏ hint không resolve bằng đoán
modify source
 delete test
 delete source
no old checksum evidence current
publication/search current guard đúng
idempotent re-index không duplicate
project isolation PASS
```

### PARTIAL/DEFERRED

```text
full in-process matrix PASS nhưng subprocess watcher DEFERRED/BLOCKED
CLI/HTTP parity DEFERRED nếu chưa có fixture
failure-injection retry atomicity PARTIAL
rename graph publication DEFERRED
```

### BLOCKED

```text
stale/deleted relation trả resolved/current
modify source không invalidate/revalidate
delete endpoint vẫn current
cross-project leak
direct SQL/file bypass
old snapshot quay lại sau retry
MCP bị trộn vào R29
secret xuất hiện trong diagnostic
```

## 15. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

R29 report phải ghi một bảng duy nhất cho full matrix:

```text
initial
modify test keep hint
modify test remove hint
modify source
delete test
delete source
idempotency
project isolation
publication/search
CLI/HTTP parity
subprocess scope
```

Mỗi dòng cần:

```text
job id/status
old/new checksum
relation status/reason
snapshot values
index/graph version
search result
```

## 16. Thứ tự code R29

```text
1. Giữ R28 initial + modify-test regression.
2. Dùng fixture mới cho delete cases, tránh state coupling.
3. Thêm modify-test remove-hint negative case.
4. Implement/verify modify-source invalidation/re-resolve.
5. Implement/verify delete-test terminal behavior.
6. Implement/verify delete-source terminal behavior.
7. Thêm idempotency/re-index assertions.
8. Thêm Project B isolation.
9. Chạy reconciliation/publication/search sau từng case.
10. Chạy CLI/HTTP parity nếu shared fixture sẵn có.
11. Giữ subprocess status tách biệt.
12. Chạy targeted/full validation.
13. Commit scope R29 riêng, không trộn MCP.
14. Push branch riêng và xác nhận remote CI đúng SHA.
15. Viết `revision-29-rp.md` bằng full-matrix evidence.
```

## 17. Kết luận

R28 đã đóng initial + modify-test in-process. R29 tăng tốc bằng cách gom toàn bộ phần còn lại của mutation lifecycle:

```text
modify test
 -> modify source
 -> delete test/source
 -> idempotency
 -> project isolation
 -> publication/search parity
```

Không tạo thêm revision chỉ cho một case nhỏ. Chỉ tách subprocess watcher nếu cần observer/runtime riêng; không dùng nó để trì hoãn các acceptance in-process đã đủ production evidence. MCP vẫn hoàn toàn ngoài phạm vi.
