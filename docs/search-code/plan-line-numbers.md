# Kế hoạch bổ sung `start_line` và `end_line` vào kết quả `code_search`

> Ngày: 2026-12-07  
> Phạm vi: Shared `code_search` domain (`CLI` / `HTTP` / `MCP stdio`) — chỉ expose metadata số dòng đã có sẵn trong bảng `code_index_symbols`, **không** đổi schema DB, **không** trả raw source.

## 1. Mục tiêu

Bảng `code_index_symbols` đã lưu sẵn hai cột `start_line INT UNSIGNED NULL` và `end_line INT UNSIGNED NULL` (`migrations/20261129000400_create_code_index_tables.up.sql:27-28`), nhưng tầng truy vấn tìm kiếm hiện chưa kéo hai cột này lên kết quả `SearchResult`.

Bổ sung `start_line` và `end_line` vào `SearchResult` (và tùy chọn cho `RelatedResult` ở mục mở rộng nếu cần) giúp agent sau khi nhận kết quả `code_search` có thể gọi `Read(path, offset=start_line, limit=end_line - start_line + 1)` đọc thẳng đúng đoạn symbol mà không phải dò dòng trong file lớn.

## 2. Phạm vi thay đổi code

### 2.1. Repository SQL (`src/modules/code_index/search_repository.rs`)

1. Thêm 2 trường vào `SearchRow`:
   ```rust
   pub start_line: Option<u32>,
   pub end_line: Option<u32>,
   ```
2. Cập nhật câu `SELECT` trong `fetch_rows()` (dòng 245) để lấy thêm `s.start_line, s.end_line` từ bảng `code_index_symbols` (vẫn giữ `LEFT JOIN` theo `s.project_id = f.project_id AND s.file_id = f.id` và giữ nguyên mọi filter `project_id`, `language`, `path`, `kind`).
   - Kết quả cấp file (không có symbol) sẽ có `start_line: None, end_line: None`.
   - Kết quả cấp symbol đã index sẽ có `start_line: Some(n), end_line: Some(m)` với `1 <= n <= m`.

### 2.2. Shared search domain (`src/modules/tools/code_search.rs`)

1. Thêm 2 trường vào `SearchResult` (`#[derive(Debug, Clone, Serialize)]`):
   ```rust
   pub start_line: Option<u32>,
   pub end_line: Option<u32>,
   ```
2. Trong `rank()` (dòng 433): map thẳng `start_line: row.start_line` và `end_line: row.end_line` vào `SearchResult`.
3. **Không** thay đổi ranking score, tie-breaker ordering, limits (`MAX_SEARCH_LIMIT`), validation hay `project_id` isolation.
4. Vì CLI, HTTP API và MCP stdio (`src/modules/mcp/server.rs` serialize `SearchResponse` trực tiếp thành `structuredContent`) đều dùng chung `code_search::search`, cả ba kênh tự động có parity mà không cần viết thêm SQL hay logic riêng ở từng adapter.

### 2.3. CLI text output (`src/cli/commands/project.rs`)

- Trong `execute_search()` (nhánh text mode, dòng 122): hiển thị thêm dòng `Lines: <start>-<end>` (hoặc `-` nếu không có số dòng) để CLI text và JSON nhất quán.
- Nhánh `--json` tự động serialize `start_line` và `end_line` từ `SearchResponse`.

### 2.4. MCP tool description (`src/modules/mcp/server.rs` — tùy chọn nhẹ)

- Giữ nguyên `inputSchema` của `code_search` để **không** đổi `schema_hash` (nếu không đổi `description` và `inputSchema` trong `tool("code_search")`, `persistence::load()` sẽ không bị lệch manifest với các DB đã đăng ký `code_search@1`).
- **Lưu ý quan trọng:** Tuyệt đối **không** sửa `description` hoặc `inputSchema` của `code_search` trừ khi chủ đích bump version hoặc có migration cập nhật `mcp_tools.description` / `schema_hash`, vì `persistence::load()` đối chiếu exact match `row.description == item.description` và `row.schema_hash == item.schema_hash`.

### 2.5. Không làm trong phạm vi này

- Không tạo migration mới (cột đã có sẵn).
- Không trả raw source snippet trong `SearchResult`.
- Không thay đổi SQL của `fetch_related` / `related_query` trong bước này (nếu sau này cần `target_start_line`/`target_end_line` cho `calls`/`references` thì tách thành một bước riêng kèm cập nhật query-plan parity test).

## 3. Tests bắt buộc

1. **Shared domain & CLI/HTTP search tests (`tests/search_code.rs`, `tests/search_api.rs`):**
   - Index một file Rust có ít nhất 2 symbol ở các dòng khác nhau qua production parser/index path (`parse_scanned_file` → `replace_file` → `reconcile_project`).
   - Assert kết quả symbol trả `start_line == Some(expected_start)` và `end_line == Some(expected_end)` với `start_line <= end_line` và `start_line >= 1`.
   - Assert kết quả file-level (nếu có row không gắn symbol) trả `start_line == None` và `end_line == None`.
   - Assert HTTP API JSON response cũng chứa đúng `start_line` và `end_line` (CLI/HTTP parity).
2. **MCP stdio test (`tests/mcp_cli_tools_local_mutation.rs`):**
   - Trong test gọi `tools/call code_search` thật (`fresh_registry_code_search_is_default_project_tool` hoặc `local_cli_code_search_lifecycle_and_stdio_execution`), assert `structuredContent.results[0]["start_line"]` và `["end_line"]` là số nguyên dương khớp với dòng thực tế của fixture Rust đã index.
   - Đảm bảo không làm thay đổi `schema_hash` / `description` của `code_search` (test `mcp_reconciliation` và `mcp_cli_tools_local_mutation` vẫn pass).

## 4. Validation commands bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_reconciliation --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Sau khi pass, nếu muốn Claude CLI dùng ngay kết quả có `start_line`/`end_line`, rebuild và cài lại binary:

```bash
cargo build --release --bin forgerust --bin forgerust-server
./target/release/forgerust install-bin --force
```

## 5. Definition of Done

```text
1. SearchRow và fetch_rows() lấy s.start_line và s.end_line từ code_index_symbols.
2. SearchResult trả start_line: Option<u32> và end_line: Option<u32> nhất quán trên CLI, HTTP và MCP stdio.
3. Không đổi inputSchema / description của MCP code_search (không gây mismatch manifest với DB đã cài).
4. Không trả raw source, không đổi ranking hay project isolation.
5. Toàn bộ tests ở mục 3 và validation commands ở mục 4 PASS.
```
