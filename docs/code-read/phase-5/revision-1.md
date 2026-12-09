# Code Read Phase 5 — Revision 1: MCP registration cho `code_read`

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-4/revision-4.md`, `docs/code-read/plan.md`  
> Trạng thái: **IMPLEMENTATION PLAN — PHASE 5 CÓ THỂ MỞ Ở SCOPE MCP REGISTRATION**

## 1. Điều kiện mở Phase 5

Có thể mở Phase 5 ở scope MCP registration vì Phase 4 cache update/eviction đã PASS ở targeted scope và các giới hạn watcher đã được ghi rõ:

```text
Phase 4 cached update/eviction: PASS (targeted local evidence)
worker_watcher: 8 passed, 0 failed, 1 ignored
rename old/new migration: NOT OPENED
index/graph publication: NOT CLAIMED
```

Phase 5 là workstream độc lập cho MCP. Ignored watcher publication test và các full-suite failures không được coi là blocker cho việc lập kế hoạch MCP, nhưng vẫn phải giữ trong evidence:

```text
full repository: FAIL/PARTIAL (`mcp_http_isolation`, `skills_api`)
ignored tests: not PASS
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

## 2. Mục tiêu Phase 5

Đăng ký `code_search` và `code_read` trong MCP surface để client có thể discover, validate schema và dispatch qua shared server-owned domain path.

Mục tiêu contract:

```text
MCP initialize/capabilities
  -> tool catalog/list
  -> code_search schema
  -> code_read schema
  -> dispatch
  -> shared domain implementation
  -> bounded response/error
```

Phase 5 không thay đổi basic CodeCache, TTL, fingerprint hoặc SourceWatcher semantics. MCP adapter chỉ là transport/registration layer; không thêm SQL, raw filesystem read hoặc cache riêng theo request.

## 3. Phạm vi

### 3.1. Trong phạm vi

- MCP tool registration cho `code_search`.
- MCP tool registration cho `code_read`.
- Capability/catalog advertisement đúng tên, description và input schema.
- Schema validation cho required/optional fields, types, bounds và unknown fields theo MCP policy.
- Dispatch `code_search` tới shared search domain.
- Dispatch `code_read` tới server-aware `read_with_cache` với AppState-owned `Arc<CodeCache>`.
- Project/session scope binding, không cho caller override trusted `project_id`.
- Error mapping bounded và machine-readable.
- MCP initialize/list/call tests ở đúng in-process hoặc subprocess scope được tuyên bố.
- Tool names/schema versioning và backward compatibility policy.

### 3.2. Ngoài phạm vi

```text
HTTP code_read/code_search route                 -> không làm
cross-process daemon/bridge cache sharing       -> Phase 6
SourceWatcher rename/full identity               -> phase watcher riêng
persistent/disk cache                            -> không làm
adapter-specific SQL                             -> không làm
production SLO/remote CI claim                   -> không claim
sửa unrelated mcp_http_isolation/skills_api       -> không làm trong Phase 5 nếu không phải regression của diff
```

Nếu MCP server hiện có infrastructure dùng chung, chỉ nối registration nhỏ nhất. Không fork domain logic cho MCP.

## 4. Contract và scope binding

### 4.1. `code_search`

MCP input phải map vào shared `SearchRequest`/domain search path đã có, không thêm SQL riêng:

```text
MCP tool input
  -> validate bounds/project scope
  -> SearchRequest
  -> code_search::search
  -> SearchResponse
```

Giữ các field/limit hiện tại của domain. Không tự mở rộng limit chỉ vì MCP schema.

### 4.2. `code_read`

MCP input phải map vào `ReadCodeRequest` và server-aware cache path:

```text
MCP tool input
  -> trusted session/project scope
  -> normalized relative path
  -> start_line/end_line/expected_sha256 validation
  -> read_with_cache(AppState-owned Arc<CodeCache>)
  -> bounded ReadCodeResponse
```

Không nhận `project_id` caller-supplied để thay thế session-bound project. Nếu schema phải chứa `project_id` vì protocol compatibility, adapter phải reject mismatch và dùng trusted scope; không silently honor override.

### 4.3. FileService/security boundary

MCP layer không được đọc file trực tiếp. Mọi source read/fingerprint/exclusion/path confinement phải đi qua domain và FileService.

Không log hoặc trả:

```text
raw source ngoài response contract được phép
secret/token/password
DATABASE_URL
Authorization header
absolute project root
```

Error phải giữ bounded code/message và không leak internal filesystem details.

## 5. Registration và capability

Cần xác định từ source hiện hành:

```text
MCP server bootstrap
capability advertisement
tool catalog/list handler
tool call dispatcher
AppState/shared context
existing code_search registration
existing error serializer
```

Không giả định tên module hoặc protocol field. Dùng `code_search` để locate từng symbol, sau đó dùng `code_read` đọc excerpt theo `path/start_line/end_line/sha256` trước khi chỉnh.

Registration phải bảo đảm:

```text
- tool name ổn định: code_search, code_read
- tool xuất hiện đúng trong catalog/list
- capability flag phản ánh registration thực tế
- schema catalog và dispatcher dùng cùng contract
- tool không đăng ký trùng
- unsupported tool trả bounded protocol error
```

Nếu server hỗ trợ tool version/description, thay đổi phải backward-compatible hoặc ghi migration rõ ràng. Không đưa claim freshness/watcher/index publication vào description nếu MCP tool chỉ trả cache/domain response.

## 6. Schema requirements

Schema phải mô tả đúng domain limits:

### `code_search`

```text
required fields đúng với SearchRequest hiện tại
query/filter/project scope bounded
result limit bounded
unknown-field policy nhất quán
```

### `code_read`

```text
path: relative string, bounded
start_line/end_line: optional bounded integers theo Phase 1
expected_sha256: optional canonical checksum string
project scope: trusted adapter context, không caller override
```

Không để schema cho phép giá trị mà domain chắc chắn reject nếu có thể dùng bounds tương ứng. Schema validation không thay thế domain validation; domain vẫn phải kiểm tra lại khi dispatch.

## 7. Dispatch và error mapping

Dispatcher phải giữ một shared path:

```text
MCP call
  -> deserialize/validate
  -> trusted scope resolution
  -> shared domain function
  -> AppError/domain error mapping
  -> MCP result/error envelope
```

Không nuốt lỗi thành success. Phân biệt tối thiểu:

```text
invalid input
project scope mismatch
path traversal/excluded path
missing file
checksum/stale mismatch semantics
read limit/capacity rejection
unknown tool
malformed MCP request
internal bounded error
```

Không trả stack trace hoặc absolute root. Không đưa raw database/auth configuration vào error.

## 8. Tests bắt buộc

### 8.1. In-process MCP tests

```text
- initialize advertises required capabilities;
- list/catalog contains code_search and code_read exactly once;
- schemas match dispatch contract;
- valid code_search call reaches shared domain path;
- valid code_read call reaches read_with_cache/AppState cache;
- second code_read range uses full cached entry;
- project isolation rejects cross-project access;
- caller project_id mismatch is rejected or trusted scope wins by explicit policy;
- traversal/excluded/missing file returns bounded error;
- invalid range/checksum returns correct error;
- unknown tool returns protocol error;
- malformed input does not panic.
```

### 8.2. Registration/duplicate tests

```text
- repeated server initialization does not register duplicate tools;
- catalog and dispatcher names remain identical;
- capability disabled/enabled state matches actual handlers;
- unsupported optional capability is not advertised.
```

### 8.3. Subprocess/stdio tests

Chỉ claim subprocess/stdio behavior nếu thực sự khởi động MCP CLI/server process và gửi initialize/list/call messages. Tách rõ:

```text
in-process registration evidence
subprocess stdio evidence
HTTP evidence (ngoài scope Phase 5)
```

Không gọi HTTP test là MCP stdio evidence và không lấy ignored test làm PASS.

### 8.4. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Chạy targeted MCP/stdio test target đã locate được. Nếu chạy full suite, báo passed/failed/ignored và giữ classification hiện tại nếu `mcp_http_isolation` hoặc `skills_api` vẫn fail.

## 9. AppState/cache integration

MCP `code_read` server-aware path phải dùng shared AppState cache:

```text
MCP server process
  -> AppState
      -> Arc<CodeCache>
  -> code_read dispatcher
      -> read_with_cache
```

Không tạo `CodeCache::new()` trong mỗi MCP request. Không claim cross-process sharing; mỗi process chỉ có cache owner của process đó cho tới Phase 6.

`code_search` và `code_read` phải giữ project scope riêng trong tất cả request/related operations. MCP transport không được nới lỏng database/file authorization.

## 10. Observability và security

Metrics bounded có thể gồm:

```text
mcp_tool_calls
mcp_tool_validation_failures
mcp_tool_dispatch_failures
mcp_code_search_calls
mcp_code_read_calls
mcp_unknown_tool_calls
```

Không log input raw nếu có thể chứa source/secret. Redact authorization/configuration. Bounded tool/path identifiers chỉ dùng khi policy cho phép.

## 11. Definition of Done

Phase 5 Revision 1 implementation plan chỉ PASS khi:

```text
1. code_search và code_read được đăng ký đúng một lần.
2. Capability/catalog/schema/dispatcher nhất quán.
3. MCP code_search dùng shared SearchRequest -> domain search path.
4. MCP code_read dùng ReadCodeRequest -> server-aware read_with_cache.
5. AppState-owned Arc<CodeCache> được dùng, không tạo cache per request.
6. Trusted project scope không bị caller override.
7. Schema/domain validation bounded và nhất quán.
8. FileService/path/exclusion/checksum/TTL/fingerprint behavior không bị bypass.
9. Error mapping machine-readable, bounded và không leak secrets/path internals.
10. In-process evidence được tách khỏi subprocess/stdio và HTTP evidence.
11. Unknown/malformed calls không panic hoặc silent-success.
12. Không thêm HTTP, daemon bridge, persistent cache hoặc SourceWatcher behavior.
13. Full-suite failures/ignored/remote CI/production SLO được báo trung thực.
```

## 12. Handoff

Phase 5 sẽ bàn giao:

```text
MCP tool names and registration
capability/catalog/schema contract
dispatch path and error mapping
trusted project/session scope policy
in-process and optional stdio evidence
AppState/cache integration boundary
```

Phase 6 mới xử lý daemon/bridge để các process/client độc lập dùng shared server-owned cache. HTTP exposure là policy riêng và không được suy ra từ MCP registration.
