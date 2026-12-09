# Code Read Phase 5 — Revision 2: Review MCP registration và dispatch

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-5/revision-1.md`  
> Trạng thái: **IMPLEMENTATION REVIEW — MCP IN-PROCESS TARGETED SCOPE ĐÃ PASS**

## 1. Kết luận từ report

Phase 5 Revision 1 đã đăng ký MCP `code_read` bên cạnh `code_search`:

```text
tools/list -> code_search + code_read descriptors
tools/call code_search -> shared SearchRequest -> code_search::search
tools/call code_read   -> trusted session project_id -> read_with_cache
                         -> FileService + session-owned Arc<CodeCache>
```

Contract hiện tại:

```text
code_read schema:
  path required
  optional line bounds
  optional canonical SHA-256
  caller-supplied project_id rejected by context-mismatch guard
```

Report xác nhận không thêm:

```text
raw filesystem
SQL
HTTP route
per-request cache
```

Validation:

```text
cargo check --all-targets                 PASS (existing warnings only)
cargo fmt --check                         PASS
cargo test --lib mcp::server ...          PASS — 9 passed, 0 failed, 0 ignored
git diff --check                          PASS
```

Phase 5 MCP registration/dispatch đã PASS ở targeted in-process scope. Tuy nhiên:

```text
local mutation suite: unrelated Unavailable fixture failures
HTTP exposure: NOT OPENED
daemon bridge: NOT OPENED
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
watcher/index/graph publication: NOT CLAIMED
```

## 2. Acceptance boundary phải giữ nguyên

```text
MCP tools/list registration: PASS (targeted in-process evidence)
code_search dispatch: shared domain path
code_read dispatch: trusted scope -> read_with_cache
AppState/session cache ownership: process-local
schema and bounded error mapping: IMPLEMENTED
direct filesystem/SQL/per-request cache: NOT USED
HTTP/daemon/remote CI/production SLO: NOT OPENED/CLAIMED
```

Không dùng targeted `mcp::server` unit tests để claim stdio subprocess, HTTP hoặc cross-process behavior.

## 3. Hướng dẫn review/code Revision 2

### 3.1. Giữ registration/catalog/dispatcher nhất quán

Mọi MCP tool phải có một nguồn tên/schema/handler rõ ràng:

```text
advertised tool name == dispatcher lookup name
catalog schema == runtime validation contract
capability flag == actual registered handler
```

Review các lỗi:

```text
code_read xuất hiện nhiều lần trong tools/list
code_read có schema nhưng dispatcher không hỗ trợ
code_search dispatch sang SQL/logic adapter riêng
unknown tool bị silent success
```

Không thêm tool alias hoặc đổi public name chỉ để vượt test nếu chưa có compatibility policy.

### 3.2. Giữ trusted project scope

`code_read` MCP request phải luôn đi qua trusted session/context project scope:

```text
MCP input
  -> resolve trusted project/session
  -> reject mismatch/override
  -> ReadCodeRequest
  -> read_with_cache(AppState-owned Arc<CodeCache>)
```

Không honor caller-supplied `project_id` nếu khác trusted scope. Nếu protocol compatibility vẫn mang field đó, mismatch phải trả bounded context error hoặc dùng policy trusted scope đã ghi rõ; không âm thầm đọc project khác.

`code_search` cũng phải giữ project scope trong domain request, related results và mọi database/file operation.

### 3.3. Không bypass FileService hoặc CodeCache

MCP adapter chỉ là transport layer. Không thêm:

```text
std::fs/tokio::fs trực tiếp
SQL riêng trong handler
CodeCache::new() mỗi request
uncached read() cho server-aware code_read
```

Flow đúng:

```text
code_read MCP call
  -> bounded schema/domain validation
  -> trusted scope + normalized relative path
  -> read_with_cache(AppState/session-owned cache)
  -> FileService on miss/stale
  -> bounded response/error
```

Không claim cross-process cache sharing; session-owned cache chỉ được chứng minh trong MCP server process hiện tại.

### 3.4. Rà soát schema và domain validation

Schema phải khớp Phase 1/3 contract:

```text
path: relative, bounded
start_line/end_line: bounded optional integers
expected_sha256: optional canonical checksum
```

Schema validation không thay thế domain validation. Domain phải tiếp tục kiểm tra:

```text
path confinement
exclusion policy
UTF-8
line range
response-byte limit
checksum/stale semantics
cache capacity/freshness
```

Nếu schema reject unknown fields, giữ behavior nhất quán với MCP protocol hiện tại. Không nới limits ở schema mà domain chắc chắn reject.

### 3.5. Error mapping phải bounded và machine-readable

Giữ phân biệt tối thiểu:

```text
malformed request
invalid input
project scope mismatch
traversal/excluded path
missing file
checksum/stale mismatch
read/capacity rejection
unknown tool
bounded internal error
```

Không trả:

```text
stack trace
absolute project root
raw source ngoài response contract
DATABASE_URL
Authorization header
secret/token/password
```

Không nuốt domain error thành MCP success hoặc empty result.

### 3.6. Giữ `code_search -> code_read` handoff

MCP `code_search` phải tiếp tục dùng shared `SearchRequest -> code_search::search -> SearchResponse`. Khi client dùng kết quả search cho `code_read`, các field evidence phải được giữ nguyên:

```text
path
start_line
end_line
sha256
```

Không transform path/line/checksum ở adapter theo cách làm mất evidence hoặc project scope. `code_read` phải consume bounded request và trả actual checksum/stale semantics theo domain.

## 4. Tests và validation

### 4.1. Nếu không có regression

Không cần lặp lại toàn bộ validation đã có chỉ để tăng số PASS. Giữ targeted in-process evidence và ghi rõ chưa có stdio/HTTP evidence.

### 4.2. Nếu có code change

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm search API hoặc AppState, chạy targeted suite tương ứng. Nếu cần chứng minh stdio, phải thực sự khởi động process và gửi initialize/list/call messages; không dùng in-process test để claim subprocess.

### 4.3. Phân loại evidence

Report phải tách:

```text
MCP in-process unit evidence
MCP subprocess/stdio evidence nếu có
HTTP evidence (ngoài Phase 5)
full all-targets
ignored tests
known unrelated failures
remote CI
production SLO
```

Local mutation suite có `Unavailable` fixture failures không được gộp vào MCP code-read PASS và cũng không được che giấu; ghi rõ target, nguyên nhân và scope.

## 5. Security và diagnostics

Không log raw MCP input nếu có thể chứa source, token hoặc credentials. Diagnostics chỉ nên chứa:

```text
tool name
bounded error code
safe project identifier
bounded request/result metadata
```

Không expose absolute filesystem path hoặc cache internals trong MCP error. Tool schema/description không được hứa hẹn watcher/index/graph freshness mà adapter chưa cung cấp.

## 6. Cập nhật report sau Revision 2

### Nếu không phát hiện regression

Thêm section:

```text
## Phase 5 Revision 2 review

Revision 2 reviewed MCP code_search/code_read registration, schema, trusted project scope, shared-domain dispatch and AppState cache usage.
The targeted in-process MCP gate remains PASS: 9 passed, 0 failed, 0 ignored.
No raw filesystem, adapter-specific SQL, per-request cache or caller project override is accepted.
The local mutation suite's unrelated Unavailable fixture failures remain separate and are not MCP code-read acceptance evidence.
Subprocess/stdio, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
```

### Nếu có finding và sửa

Ghi exact:

```text
finding: file:line + MCP method/input
expected/actual result
violated scope or transport invariant
minimal fix
files changed
new/updated tests
commands and exact results
remaining limitation
```

Không đổi historical evidence hoặc gộp HTTP/stdio evidence vào in-process PASS.

## 7. Definition of Done

Revision 2 hoàn tất khi:

```text
1. code_search/code_read registration, catalog, schema và dispatcher nhất quán.
2. code_search dùng shared domain search path.
3. code_read dùng trusted scope và read_with_cache.
4. AppState/session-owned Arc<CodeCache> không bị tạo per request.
5. Caller project_id override bị reject hoặc xử lý theo trusted policy rõ ràng.
6. FileService/path/exclusion/line/checksum/freshness limits không bị bypass.
7. Error mapping bounded, machine-readable và không leak secrets/internal paths.
8. Unknown/malformed calls không panic hoặc silent-success.
9. In-process evidence được tách khỏi stdio/HTTP/daemon claims.
10. Local mutation fixture failures được báo riêng.
11. Không mở HTTP, daemon bridge, persistent cache hoặc watcher behavior.
12. Full-suite/ignored/remote CI/production SLO classification trung thực.
```

## 8. Handoff

Phase 5 MCP registration/dispatch có thể được xem là ổn định ở targeted in-process scope sau review này. Artifact bàn giao:

```text
code_search/code_read tool registration
capability/catalog/schema contract
trusted project/session scope policy
shared domain dispatch
AppState/cache integration
bounded MCP error mapping
in-process evidence and limitations
```

Phase 6 mới mở daemon/bridge cho cross-process shared-cache semantics. HTTP exposure là policy riêng; stdio evidence chỉ được claim sau khi chạy subprocess thực tế.
