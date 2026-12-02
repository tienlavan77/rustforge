# R2 — Trạng thái code và các phần còn thiếu của Search Phase 1

> Ngày: 2026-12-01
>
> Tài liệu đối chiếu: `phase-1-rp.md`, `phase-1-r1-rp.md`, `phase-1-r1.md`
>
> Kết luận: **CODE ĐÃ CÓ — FOUNDATION PASS — PRODUCTION RELEASE CHƯA HOÀN TẤT**

## 1. Kết luận ngắn

Phase 1 không còn là kế hoạch trên tài liệu. Code search đã được triển khai và có thể chạy qua CLI.

```text
Phase 1 code: EXISTS
Search foundation: PASS
Database integration: PASS
CLI adapter: PASS
Production release: PENDING
```

Không được hiểu trạng thái `PARTIAL` là chưa có code. `PARTIAL` nghĩa là code đã chạy được nhưng còn các hạng mục release chưa hoàn tất.

## 2. Code Phase 1 hiện có

### 2.1. Search tool

```text
src/modules/tools/code_search.rs
src/modules/tools/mod.rs
src/modules/mod.rs
```

`code_search.rs` hiện chứa:

```text
SearchRequest
MatchedField
SearchResultStatus
SearchResult
SearchResponse
search()
validate()
normalize()
rank()
```

Tool đang thực hiện flow:

```text
SearchRequest
  -> validate
  -> normalize query
  -> query code_index_files/code_index_symbols
  -> đọc code_index_metadata
  -> rank
  -> trả SearchResponse
```

### 2.2. CLI adapter

```text
src/cli/command.rs
src/cli/commands/project.rs
```

Command đã có:

```bash
forgerust project search \
  --project-id <id> \
  --query "đăng ký user" \
  --limit 10
```

Options hiện có:

```text
--project-id
--query
--language
--path
--kind
--limit
--json
```

CLI gọi `CodeSearchTool` và không tự parse source hoặc tự scan filesystem.

### 2.3. Integration test

```text
tests/search_code.rs
```

Test production-path đã kiểm tra:

```text
parser registry
transactional index repository
MariaDB code index rows
CodeSearchTool
project scope
language/path/kind filters
ranking
checksum
current status
cross-project isolation
```

## 3. Cách chạy hiện tại

### Text output

```bash
forgerust project search \
  --project-id 10 \
  --query "đăng ký user" \
  --limit 10
```

### JSON output

```bash
forgerust project search \
  --project-id 10 \
  --query "AuthService::register" \
  --limit 10 \
  --json
```

JSON result hiện có các evidence chính:

```text
project_id
query
terms
index_version
results[].path
results[].symbol_key
results[].name
results[].kind
results[].language
results[].score
results[].matched_fields
results[].sha256
results[].index_version
results[].status
```

## 4. Các phần đã PASS

### 4.1. Deterministic query normalization

Đã hỗ trợ alias tiếng Việt/Anh và longest-match phrase:

```text
đăng ký  -> register, registration, signup
đăng nhập -> login, signin, authenticate
người dùng -> user, account
mật khẩu -> password, hash_password, verify_password
vai trò -> role
```

Qualified Rust symbol vẫn được giữ để search:

```text
AuthService::register
```

### 4.2. Project scope

Search query có điều kiện project bắt buộc:

```sql
WHERE f.project_id = ?
```

Integration test đã kiểm tra project A không trả rows của project B.

### 4.3. Indexed evidence

Search lấy dữ liệu từ Code Index thật, không tự tạo path hoặc symbol. Result có:

```text
path
symbol key
checksum
index version
status
```

### 4.4. Explainable deterministic ranking

Kết quả được sắp xếp theo:

```text
score giảm dần
path tăng dần
symbol_key tăng dần
```

`matched_fields` được trả cùng result để giải thích field đóng góp vào score.

### 4.5. Filters

Đã có filter:

```text
language
path prefix
symbol kind
limit 1..50
```

## 5. Các phần còn thiếu để đạt production release

## 5.1. Tách SQL khỏi tool

Hiện trạng:

```text
src/modules/tools/code_search.rs
  -> chứa trực tiếp sqlx::query_as()
```

Theo boundary trong kế hoạch, nên tách thành:

```text
src/modules/code_index/search_repository.rs
```

Mục tiêu sau khi tách:

```text
CodeSearchTool
  -> validate/normalize/orchestrate/rank

SearchRepository
  -> SQL/database access
```

Đây là hạng mục kiến trúc P1, không phủ nhận code search hiện đang hoạt động.

## 5.2. Stale checksum mutation fixture

Hiện đã có current status test, nhưng chưa có fixture riêng đầy đủ cho các tình huống:

```text
symbol content_sha256 khác file sha256
code_index_metadata.status khác ready
row.index_version lớn hơn publication version
source revision thay đổi nhưng result cũ còn trong projection
```

Cần thêm test để xác nhận stale result không bị trả như current.

## 5.3. Xác minh `code_index_metadata` semantics

Search đang dùng:

```sql
SELECT index_version, status
FROM code_index_metadata
WHERE project_id = ?
```

Cần tài liệu hóa và test:

```text
ai ghi metadata
status ready có nghĩa gì
index_version liên hệ thế nào với code_index_files.index_version
metadata có atomic với file projection hay không
```

Không nên tuyên bố current mạnh hơn evidence mà metadata thực sự cung cấp.

## 5.4. HTTP search endpoint

Chưa có endpoint:

```http
GET /api/projects/{project_id}/search?q=...
```

Có hai lựa chọn release:

```text
A. Giữ HTTP là điều kiện Phase 1 production -> Phase 1 tiếp tục pending.
B. Chuyển HTTP sang Phase 1.1/Phase 2 -> cập nhật acceptance criteria.
```

Nếu triển khai, HTTP phải gọi cùng tool với CLI, không được tạo search logic thứ hai.

## 5.5. CLI JSON integration smoke test

CLI đã có `--json`, nhưng chưa có test riêng chạy command và kiểm tra JSON output end-to-end.

Cần xác nhận:

```text
--json trả JSON hợp lệ
không trộn text log vào stdout
field checksum/index_version/status tồn tại
empty result vẫn có response hợp lệ
```

## 5.6. `Unsupported` status

Enum hiện có:

```text
Current
Stale
Unsupported
```

Nhưng production path hiện chỉ tạo `Current` hoặc `Stale`.

Cần chọn một hướng:

```text
- bỏ Unsupported khỏi Phase 1 contract;
- hoặc định nghĩa điều kiện Unsupported và thêm test.
```

## 6. Không làm trong R2

R2 không mở rộng các hạng mục sau:

```text
- graph expansion callers/callees/imports;
- tự resolve ambiguous relation;
- semantic search JS/TS/JSX/TSX/PHP/CSS;
- embedding;
- LLM query expansion;
- FULLTEXT projection;
- source-content search ngoài index metadata.
```

Các phần này chỉ được xem xét sau khi Phase 1 production gates hoàn tất và có evidence Code Graph thật.

## 7. R2 action list

### P0 — release correctness

```text
[ ] thêm stale checksum/index-version mutation fixture;
[ ] xác minh code_index_metadata publication semantics;
[ ] thêm cross-project test nếu chưa có trong CI target chính;
[ ] thêm CLI JSON integration smoke test.
```

### P1 — architecture

```text
[ ] tách SQL sang src/modules/code_index/search_repository.rs;
[ ] giữ CodeSearchTool làm orchestration/ranking layer;
[ ] quyết định Unsupported status;
[ ] cập nhật report sau khi các thay đổi được test.
```

### Milestone decision

```text
[ ] quyết định HTTP là Phase 1 production gate hay Phase 1.1;
[ ] nếu triển khai HTTP, dùng chung CodeSearchTool;
[ ] thêm authentication và project scope từ route parameter.
```

## 8. Acceptance checklist

### Đã đạt

```text
[x] code search tool tồn tại trong src/modules/tools;
[x] CLI project search tồn tại;
[x] query Việt/Anh deterministic;
[x] search Code Index thật;
[x] project scope;
[x] ranking deterministic;
[x] matched_fields;
[x] checksum và index_version;
[x] database integration evidence;
[x] cross-project isolation evidence;
[x] không graph expansion suy diễn;
[x] không LLM/embedding.
```

### Chưa đạt

```text
[ ] stale mutation fixture riêng;
[ ] metadata publication semantics hoàn chỉnh;
[ ] CLI JSON smoke test;
[ ] repository boundary hoàn chỉnh;
[ ] quyết định HTTP production scope;
[ ] Unsupported status được định nghĩa hoặc loại bỏ.
```

## 9. Kết luận R2

Code Phase 1 **đã có và đang chạy được**. Không cần viết lại từ đầu.

Trạng thái chính xác:

```text
Code implementation: PASS
Foundation: PASS
Database integration: PASS
CLI: PASS
Production release: PENDING
```

Công việc tiếp theo là hoàn thiện evidence và boundary, không phải bắt đầu lại search tool. Graph expansion, semantic cross-language và LLM vẫn phải giữ ngoài Phase 1 cho đến khi có kiểm chứng bằng code/index/database thật của ForgeRust.
