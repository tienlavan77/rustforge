# MCP `code_search` Registration — Repair Plan R2

> Ngày: 2026-12-07  
> Input: [`report-register.md`](report-register.md)  
> Previous handoff: [`rg-register-r1.md`](rg-register-r1.md)  
> Status: **PARTIAL — implementation đã tiến triển, lifecycle thực tế chưa nghiệm thu**

## 1. R2 không điều tra vòng mới: phải hoàn tất evidence bằng code/test thật

`report-register.md` ghi nhận R1 đã sửa các điểm contract quan trọng:

```text
- không seed code_search vào default initialize/global policy;
- enable compiled code_search sau publish/disable;
- khôi phục active Admin actor cho local registration;
- đổi dispatcher thành MCP CLI command failed;
- map local lifecycle errors qua AppError;
- loader đọc thêm một row để phát hiện overflow;
- local mutation nhận revision/mutation_id từ CLI;
- đọc nullable audit digest bằng nested Option.
```

Các thay đổi này mới có compile và targeted MCP evidence. Chưa có bằng chứng end-to-end trên `Fixture::isolated()` cho:

```text
register-builtin -> draft
publish -> published
enable -> enabled
project tools add -> project exposure
tools/list -> code_search visible
tools/call -> SearchResponse thật
restart -> registry/audit vẫn hợp lệ
```

R2 yêu cầu coder triển khai test lifecycle thật và sửa các failure test tìm được. Không cập nhật report thành PASS chỉ vì compile hoặc mapping test pass.

## 2. P0 — Test local CLI subprocess trước

### 2.1. Tạo test bắt buộc

Thêm targeted integration test, ưu tiên file:

```text
tests/mcp_cli_tools_local_mutation.rs
```

Dùng:

```text
Fixture::isolated()
CARGO_BIN_EXE_forgerust
DATABASE_URL của fixture
AUTH_JWT_SECRET của fixture
```

Không dùng database trong `.env`, database shared hoặc project ID cố định.

Test phải chạy binary thật cho registration:

```bash
mcp tools register-builtin --builtin code_search --yes
```

Assert:

```text
exit 0
stderr không chứa “MCP admin command failed”
stdout/JSON có code_search@1
status = draft
registry revision tăng đúng một lần
mcp_tools có handler_key = code_search
mcp_tool_capabilities có CodeSearch
```

Chạy lần hai với cùng builtin và assert:

```text
exit 0
idempotent = true
revision không tăng thêm
không tạo audit/revision duplicate
```

### 2.2. Failure-path tests

Không nuốt lỗi thành một `registry_unavailable` chung trước CLI boundary. Với mỗi failure, test stderr chỉ chứa thông tin an toàn:

```text
actor missing
registry head missing
schema/column decode
unique conflict
invalid lifecycle transition
```

`McpAdminError::category()` là phân loại bounded, không phải nguyên nhân chi tiết. Coder phải bảo đảm category được dùng đúng ở local CLI và không log:

```text
DATABASE_URL
password/token
SQL query hoặc bind value
raw source
full audit payload
```

Không tạo thêm error enum. Giữ:

```rust
crate::shared::error::AppError
```

ở CLI boundary và giữ `McpAdminError` cho MCP module/public HTTP mapping.

## 3. P1 — Hoàn tất lifecycle trên cùng fixture

### 3.1. Register → publish

Sau register, đọc revision từ fixture DB trong test hoặc dùng output receipt đã lọc. Gọi CLI với đúng contract:

```bash
cargo run -- mcp tools publish \
  --name code_search \
  --version 1 \
  --expected-revision <current_revision> \
  --mutation-id <fresh-uuid> \
  --reason-code release
```

Assert:

```text
exit 0
status = published
revision tăng đúng một
receipt.name = code_search
receipt.version = 1
```

### 3.2. Publish → enable

Dùng revision mới và mutation ID mới:

```bash
cargo run -- mcp tools enable \
  --name code_search \
  --version 1 \
  --expected-revision <current_revision> \
  --mutation-id <fresh-uuid> \
  --reason-code release
```

Assert:

```text
exit 0
status = enabled
revision tăng đúng một
```

Nếu fail `policy_required`, sửa lifecycle/policy contract trong production code và test, không seed global allow chỉ để pass. Registry enabled và project exposure phải vẫn là hai trạng thái khác nhau.

### 3.3. Project exposure

Tạo project A/B trong fixture. Chỉ add A:

```bash
cargo run -- mcp project tools add \
  --project-id <project-a> \
  --name code_search \
  --version 1 \
  --yes
```

Assert:

```text
A thấy code_search
B không thấy code_search
global session không tự thấy code_search
```

Không insert policy trực tiếp bằng SQL để bypass CLI.

## 4. P2 — Audit, rollback và restart

### 4.1. Audit legacy

Fixture phải có ca:

```text
event_digest = NULL
previous_digest = NULL
```

Kiểm tra production path:

```text
register hoặc mutation sau legacy row
integrity verify
restart/reload registry
integrity verify lại
```

Nested `Option` chỉ được giữ nếu test chứng minh đúng semantics:

```text
None = không có row
Some(None) = có row nhưng digest NULL
Some(Some(value)) = digest có giá trị
```

Không xóa, sửa hoặc backfill audit lịch sử để làm verifier pass.

### 4.2. Atomic rollback

Tạo failure có kiểm soát trong fixture, ví dụ schema constraint hoặc injected test-only failure ở boundary được allowlist. Assert sau failure:

```text
mcp_tools không có row mới
capabilities không có row mới
policies không có row mới
registry revision không đổi
không có committed receipt
không có committed audit
```

Nếu có rejected audit theo contract, kiểm tra nó được ghi đúng và không làm hỏng chain. Không dùng lỗi giả từ shared DB.

### 4.3. Idempotency

Chạy lại từng bước với mutation ID/điều kiện phù hợp. Phân biệt:

```text
same mutation payload -> trả receipt cũ hoặc kết quả idempotent
same mutation ID, payload khác -> conflict
stale revision -> registry_revision_conflict
```

## 5. P3 — MCP stdio `code_search` thật

Tạo fixture code bằng production parser/index/reconciliation path, không insert relation/index rows chỉ để benchmark pass. Sau đó spawn:

```bash
mcp-server --project-id <project-a>
```

Gửi JSON-RPC:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"code_search","arguments":{"query":"register","limit":10}}}
```

Assert response:

```text
initialize thành công
tools/list có code_search sau khi expose A
tools/call thành công
structuredContent.project_id == project_a
results có số lượng thực tế và fixture-known symbol/path
mỗi result giữ path, symbol, score, matched_fields, checksum/index evidence
không trả raw source
```

Negative cases:

```json
{"name":"code_search","arguments":{"project_id":999,"query":"register"}}
```

phải trả:

```text
project_context_mismatch
```

Các case khác:

```text
limit=51 -> invalid_request
query="" -> invalid_request
relation="arbitrary" -> invalid_request
session không project -> project_context_required hoặc tool không visible
project B chưa expose -> code_search không xuất hiện
```

Nếu B được expose riêng, truy vấn B phải không trả symbol chỉ thuộc A. Không kiểm tra isolation bằng cách chỉ so sánh tool name; phải kiểm tra `structuredContent.project_id` và result paths/evidence.

## 6. P4 — Validation commands

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_reconciliation --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu test nào không tồn tại, phải tạo test hoặc ghi `NOT AVAILABLE`; không ghi PASS cho command chưa chạy.

Evidence phải ghi:

```text
exact command
exit code
passed/failed/ignored
fixture database/project scope
revision before/after
status transitions
receipt summary
audit verification result
actual tools/list visibility
actual code_search result count
```

## 7. Không được claim

Cho tới khi P0–P4 có evidence, giữ:

```text
MCP code-search: PARTIAL
CLI lifecycle: NOT VERIFIED
stdio code_search call: NOT VERIFIED
```

Không claim:

```text
registration PASS
agent can call code_search
full all-targets PASS
remote CI PASS
production SLO
```

Warning `find_by_slug` không liên quan và không cần sửa trong R2 trừ khi có requirement độc lập.

## 8. Ghi chú đối chiếu working tree hiện tại cho coder

Khi tiếp nhận R2, coder lưu ý các điểm đã được chỉnh sẵn trong working tree và cần **tự chạy kiểm chứng** (chưa được tính là PASS):

1. `src/modules/mcp/persistence.rs`:
   - Nhánh `Register` đã bỏ việc tạo policy mặc định (`global` và `project` wildcard với `project_id = NULL`) cho `code_search`, tránh trường hợp mọi project đều tự thấy tool trước khi chạy `mcp project tools add`.
   - `local_mutate()` đã bỏ nhánh short-circuit trả receipt giả khi tool đã ở `published`/`enabled`, để replay/conflict/stale revision đi đúng qua `mutate()`.
   - Coder vẫn cần kiểm tra `src/modules/mcp/server.rs` (`phase1_tool_descriptors()`) và `tests/mcp_http_compat.rs` xem `code_search` có vô tình bị expose trên HTTP transport hay không; nếu ngoài phạm vi stdio-only thì tách rõ khỏi HTTP visibility.
2. `src/modules/mcp/integrity.rs`:
   - `verify_on()` đã cập nhật để chấp nhận prefix audit legacy (`previous_digest IS NULL AND event_digest IS NULL`) đứng trước chuỗi digest mới, và vẫn từ chối nếu xuất hiện row `NULL` xen sau chuỗi đã có digest.
   - Coder phải chạy lại test `mcp_audit_retention` (hoặc test audit integrity tương ứng) để chắc chắn không làm hỏng case tamper detection hiện có.
3. `tests/mcp_cli_tools_local_mutation.rs`:
   - Đã có sẵn test `local_cli_code_search_lifecycle_and_stdio_execution` và `registry_loader_rejects_catalog_overflow` trên `Fixture::isolated()`, nhưng **chưa chạy**; coder cần chạy, sửa nếu fail, và bổ sung thêm các ca còn thiếu:
     - atomic rollback khi một bước giữa transaction fail;
     - các failure-path stderr cụ thể hơn ngoài `missing_actor` (ví dụ `registry_head` thiếu hoặc invalid transition);
     - kiểm tra HTTP visibility (không để `code_search` lọt ra HTTP nếu scope là stdio-only).

## 9. Definition of done R2

R2 chỉ hoàn tất khi:

```text
1. Local register subprocess pass trên Fixture::isolated().
2. Register lặp lại idempotent và không tăng revision/audit ngoài contract.
3. Publish và enable pass với revision/mutation ID đúng (không dùng short-circuit receipt giả).
4. Không tự cấp global hoặc wildcard project CodeSearch policy ngoài contract.
5. Project A exposure pass; B/global isolation pass; HTTP visibility đúng scope.
6. Audit legacy nullable digest, tamper detection và restart pass.
7. Rollback và conflict paths được test.
8. tools/list có code_search và tools/call trả SearchResponse thật.
9. project_id override, limit và relation validation pass.
10. Reports được cập nhật bằng evidence mới (command, exit code, số kết quả thật); không nâng status bằng compile-only evidence.
```
