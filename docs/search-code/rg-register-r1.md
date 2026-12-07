# Registration `code_search` — Revision R1

> Ngày: 2026-12-07  
> Báo cáo đầu vào: [`report-register.md`](report-register.md)  
> Hướng dẫn trước: [`repair-register.md`](repair-register.md)  
> Trạng thái: **IMPLEMENTATION HANDOFF — PARTIAL, chưa nghiệm thu lifecycle**

## 1. Kết luận từ report-register.md

Lỗi đang quan sát được:

```text
cargo run -- mcp tools register-builtin --builtin code_search --yes
MCP admin command failed: MCP local builtin registration failed: registry_unavailable
```

Đây là local ForgeRust CLI, không phải MCP admin HTTP. Warning `find_by_slug` là warning không liên quan và không được dùng để giải thích failure.

Nguyên nhân gốc **chưa được xác minh**. Không được kết luận là thiếu admin actor, lỗi nullable `event_digest`, lỗi migration, policy hoặc registry bound chỉ từ `registry_unavailable`.

Implementation hiện có các dấu hiệu cần sửa/kiểm chứng:

1. `local_register_builtin` đang chọn user active đầu tiên làm actor audit; đây là thay đổi nguy hiểm nếu không có contract local operator rõ ràng.
2. CLI bọc lỗi thành `InternalServerError` nhưng dispatcher vẫn in tiền tố `MCP admin command failed`, làm sai ngữ nghĩa local CLI.
3. `audit::append` đọc `event_digest` nullable trong khi integrity verifier phân biệt legacy audit và digest chain.
4. `load()` dùng `LIMIT 5` nhưng chỉ reject khi `len > 5`; overflow không thể được phát hiện.
5. `enable` chưa có lifecycle path cho `code_search`; published `code_search` sẽ rơi vào `policy_required`.
6. `local_mutate` tự lấy revision/tạo mutation ID, trong khi CLI transition arguments yêu cầu caller cung cấp revision và mutation ID.
7. `initialize`/register có nguy cơ tự cấp global policy cho `code_search`, trái với yêu cầu project exposure riêng.

## 2. Việc coder phải làm ngay

### 2.1. Tạo reproducer cô lập trước khi sửa

Tạo targeted integration test bằng binary thật:

```text
Fixture::isolated()
run migrations
seed registry mặc định
seed trạng thái: skill tools enabled + preview draft
spawn CARGO_BIN_EXE_forgerust
DATABASE_URL = fixture database
AUTH_JWT_SECRET = fixture secret
run: mcp tools register-builtin --builtin code_search --yes
```

Test phải ghi:

```text
exit code
stderr đã redacted
registry revision trước/sau
mcp_tools rows trước/sau
audit rows trước/sau
```

Không chạy reproducer trên database lấy từ `.env` hoặc database dùng chung. Không log `DATABASE_URL`, password, token, SQL bind values, raw source hoặc toàn bộ audit payload.

### 2.2. Xác định chính xác bước fail

Trong local registration, ghi context an toàn tại từng boundary:

```text
lookup local actor
read/lock mcp_registry_head
read existing tool
insert mcp_tools
insert mcp_tool_capabilities
insert mcp_tool_policies
insert mcp_registry_revisions
update mcp_registry_head
append mcp_audit_events
commit
```

Context chỉ gồm:

```text
step name
error category: row_missing / column_decode / database / constraint / pool_timeout
SQLSTATE hoặc vendor code nếu có
```

Không đổi tất cả thành `registry_unavailable` trước khi CLI nhận được context. Tuy nhiên public HTTP response vẫn phải giữ redacted `McpAdminError` contract; chi tiết chỉ đi qua app error/log nội bộ.

### 2.3. Dùng error type chung của app

Không tạo `LocalUnavailable`, `CliMcpError` hoặc một error enum mới.

Dùng:

```rust
crate::shared::error::AppError
```

ở CLI boundary. Quy tắc:

```text
invalid input  -> AppError::BadRequest
not found      -> AppError::NotFound
lifecycle conflict -> AppError::Conflict
DB/internal failure -> AppError::InternalServerError
```

Giữ `McpAdminError` cho MCP module/HTTP mapping. Sửa dispatcher message từ:

```text
MCP admin command failed
```

thành tên đúng cho command, ví dụ:

```text
MCP CLI command failed: ...
```

Không hiển thị lỗi HTTP/admin token khi chạy `mcp tools ...` local.

## 3. Sửa actor và audit đúng contract

### 3.1. Actor

Không dùng:

```sql
SELECT id FROM users WHERE is_active=1 ORDER BY id LIMIT 1
```

để giả lập operator. Actor audit phải là một trong:

```text
operator identity được CLI xác định rõ
hoặc test-only identity trong Fixture::isolated()
hoặc admin actor hiện có nếu lifecycle contract yêu cầu admin
```

Nếu local registration không có identity contract, trả lỗi rõ ràng `local_operator_required` qua `AppError::Unauthorized` hoặc `AppError::Forbidden` theo semantics đã dùng trong app; không tự chọn user.

Các thao tác protected (`drain`, `disable`, `remove`) vẫn phải giữ approval guard. Không làm yếu admin/approval chỉ để registration pass.

### 3.2. Nullable audit digest

Tạo test legacy row có:

```text
event_digest = NULL
previous_digest = NULL
```

Xác nhận riêng:

```text
append sau legacy row
integrity verify
restart/reload registry
```

Nếu `query_scalar(...).fetch_optional()` không decode được row có NULL, sửa kiểu đọc để phân biệt:

```text
không có row
có row nhưng digest NULL
có row với digest
```

Không xóa/chỉnh audit lịch sử, không tắt integrity verifier, không biến legacy row thành digest giả để làm test pass.

## 4. Sửa lifecycle registration

### 4.1. Register

`register-builtin` phải:

```text
chỉ nhận name có trong compiled built-in catalog
tạo code_search@1 ở draft
ghi capability CodeSearch
ghi receipt + revision + audit trong cùng transaction
rollback toàn bộ nếu một bước fail
idempotent khi chạy lặp lại
```

Sửa bound loader theo pattern:

```text
đọc tối đa BUILTIN_CATALOG_BOUND + 1
reject nếu có dòng thứ bound + 1
```

Không dùng `LIMIT 5` rồi kiểm tra `len > 5`, vì điều kiện đó không thể xảy ra.

### 4.2. Publish/enable

Chốt và test rõ contract:

```text
register -> draft
publish -> published
enable -> enabled
```

`enable` cho `code_search` phải có path hợp lệ nhưng không tự biến tool thành globally callable nếu product yêu cầu project exposure.

Tách hai khái niệm:

```text
registry enabled = handler được phép tồn tại
project exposure = project cụ thể được phép thấy/gọi tool
```

Không seed global `CodeSearch` policy mặc định trong `initialize` nếu acceptance yêu cầu chỉ project được expose mới thấy tool.

`local_mutate` phải dùng đúng revision/mutation contract của CLI, hoặc đổi CLI help/argument contract nhất quán. Không vừa yêu cầu `--expected-revision`/`--mutation-id` vừa tự bỏ qua chúng.

### 4.3. Project exposure

Sau khi tool enabled:

```bash
cargo run -- mcp project tools add \
  --project-id <fixture-project-a> \
  --name code_search \
  --version 1 \
  --yes
```

Không hard-code project ID `10`. Không expose bằng cách chèn SQL trực tiếp.

## 5. MCP stdio acceptance

Sau lifecycle, tạo fixture code qua production path:

```text
parse_scanned_file
replace_file/index
reconcile_project
```

Spawn binary thật:

```text
mcp-server --project-id <project-a>
```

Gửi:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","limit":10}}}
```

Assert:

```text
code_search xuất hiện trong tools/list sau project exposure
structuredContent.project_id == project_a
results có số lượng thực tế > 0 với fixture known-good
mỗi result chỉ có path/symbol/score/matched_fields/index evidence cần thiết
không trả raw source
```

Negative cases bắt buộc:

```text
arguments.project_id -> project_context_mismatch
limit=51 -> invalid_request
query rỗng -> invalid_request
relation không allowlist -> invalid_request
project B chưa expose -> code_search không xuất hiện
project B không nhận kết quả riêng của project A
session không có project -> project_context_required hoặc tool không visible
```

Chạy lại sau restart và xác nhận registry/audit vẫn load được.

## 6. Commands và evidence bắt buộc

```bash
cargo fmt --all
cargo check --all-targets
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --nocapture --test-threads=1
```

Thêm targeted test cho:

```text
local registration subprocess
register idempotency
rollback on audit failure
legacy nullable digest
publish/enable revision contract
code_search stdio call
project isolation
```

Report phải ghi:

```text
exact command
exit code
passed/failed/ignored
registry revision before/after
tool status
audit/revision receipt summary
actual search result count
project ID scope (fixture only)
```

Không claim:

```text
MCP registration PASS
code_search available to agents
full all-targets PASS
remote CI PASS
production SLO
```

cho tới khi có bằng chứng tương ứng.

## 7. Definition of done

Chỉ kết luận R1 hoàn tất khi tất cả điều kiện sau đạt:

```text
1. local CLI không còn in sai “MCP admin command failed”.
2. Nguyên nhân registration failure được xác minh bằng fixture cô lập.
3. AppError chung được dùng ở CLI boundary; không có error enum riêng.
4. Actor/audit đúng contract, không chọn user ngẫu nhiên.
5. register draft thành công và idempotent.
6. publish/enable dùng đúng revision/mutation contract.
7. code_search không tự mở global access ngoài project exposure policy.
8. project tools add thành công trên fixture project.
9. tools/list và tools/call stdio trả kết quả code search thật.
10. project isolation, project_id override và limits đều được test.
11. Chỉ báo PASS cho evidence đã chạy; mọi phần còn thiếu ghi PARTIAL/BLOCKED.
```
