# `code_read` Phase 1 — Shared Domain và FileService Boundary

> Ngày: 2026-12-07  
> Revision: 1  
> Trạng thái: **IMPLEMENTATION PLAN — chưa triển khai code**  
> Phạm vi: xây dựng contract/domain cho `code_read`; chưa triển khai CodeCache, watcher, MCP registry hoặc daemon bridge.

## 1. Mục tiêu phase

Tạo nền tảng shared domain cho tool `code_read`, bảo đảm mọi lần đọc source đều:

```text
CLI / HTTP / MCP adapter
  -> ReadCodeRequest
  -> modules::tools::code_read::read()
  -> FileService
  -> ReadCodeResponse
```

Phase này chỉ hoàn thiện behavior đọc file trực tiếp qua `FileService`. Cache sẽ được thêm ở Phase 2; watcher ở Phase 4; MCP tool registration và daemon bridge ở các phase sau.

## 2. Bối cảnh production hiện tại

Code search đã trả metadata để agent chuyển sang đọc source:

```text
code_search result
  -> path
  -> start_line
  -> end_line
  -> sha256
  -> code_read request
```

Các boundary cần giữ nguyên:

- `src/modules/files/service.rs`: filesystem/project-root boundary và checksum.
- `src/modules/files/excerpt.rs`: excerpt/path pattern policy hiện có.
- `src/modules/tools/code_search.rs`: shape của `SearchResult`, gồm `start_line`/`end_line`.
- `src/cli/commands/project.rs`: CLI adapter phải gọi shared domain, không tự đọc file.
- `src/modules/mcp/server.rs`: sau này sẽ gọi shared domain với `project_id` lấy từ session.
- `src/worker/file_watcher.rs`: chưa sửa trong Phase 1.

Code search chỉ là candidate location/evidence; không được dùng `path`, line range hoặc checksum để bypass FileService validation.

## 3. Phạm vi thay đổi

### 3.1. Trong phạm vi

1. Tạo module shared `code_read`, dự kiến:
   ```text
   src/modules/tools/code_read.rs
   ```
2. Định nghĩa request/response/error contract dùng chung cho các adapter.
3. Validate path, project scope, line range và bounded output.
4. Đọc source qua `FileService` duy nhất.
5. Tính hoặc sử dụng checksum từ `FileService`.
6. Cắt excerpt theo line range 1-based, inclusive.
7. So sánh checksum hiện tại với `expected_sha256` từ `code_search`.
8. Bổ sung unit/domain tests và integration tests cần thiết.
9. Cập nhật module exports và documentation plan nếu cần.

### 3.2. Ngoài phạm vi

- `CodeCache`, LRU, TTL hoặc 500 MB capacity.
- Background sweeper.
- SourceWatcher cache update/eviction.
- MCP catalog, `tools/list`, `tools/call` hoặc schema registration.
- HTTP exposure mới.
- Daemon/Unix-socket/HTTP bridge.
- File write/edit behavior.
- Database migration hoặc SQL search query mới.
- Raw source snippet trong `code_search` response.

## 4. Contract đề xuất

### 4.1. Request

```rust
pub struct ReadCodeRequest {
    pub project_id: u64, // server/session-bound; không nhận override từ caller
    pub path: String,    // project-relative path
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub expected_sha256: Option<String>,
}
```

Semantics:

- `project_id` do trusted adapter/domain caller bind vào context; agent không được tự chọn project khác.
- `path` phải là relative path trong project root.
- `start_line` và `end_line` là 1-based, inclusive.
- Nếu không có range, dùng default bounded range đã chốt trong Phase 0; không đọc/trả vô hạn.
- `expected_sha256` là checksum từ `code_search`, không phải authorization token.

### 4.2. Response

```rust
pub struct ReadCodeResponse {
    pub project_id: u64,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub total_lines: u32,
    pub sha256: String,
    pub content: String,
    pub truncated: bool,
    pub stale_against_expected: bool,
}
```

Có thể thêm `cache_hit` ở Phase 2; Phase 1 không được giả lập cache status.

Response phải phản ánh file đã được FileService đọc thật. `stale_against_expected=true` chỉ nói index/search evidence khác file hiện tại; không được ghi đè checksum hiện tại bằng checksum cũ.

### 4.3. Error contract

Dùng error convention chung của application (`AppError` hoặc error type domain hiện có), không tạo adapter-specific error enum không cần thiết. Cần map được tối thiểu:

```text
invalid_path
invalid_line_range
read_limit_exceeded
file_not_found
file_excluded_or_denied
project_context_mismatch
invalid_utf8_or_unsupported_content
checksum_invalid
```

Không đưa absolute filesystem root, secret, token, password hoặc raw source vào error message.

## 5. FileService integration

### 5.1. Bắt buộc dùng API boundary hiện có

`code_read` phải gọi `FileService` với `project_id` đã bind:

```rust
FileService::read_file(project_id, relative_path)
```

Nếu implementation cần hard byte limit, dùng hoặc mở rộng API bounded trong `FileService`, thay vì gọi `std::fs::read`, `tokio::fs::read` hoặc resolve project root trực tiếp tại `code_read`.

### 5.2. Path và policy

FileService phải là nơi quyết định:

- path có nằm trong project root hay không;
- path tuyệt đối có bị reject không;
- `..`, NUL, control character và path malformed;
- file có bị exclude/sensitive policy chặn không;
- project ID có map đúng project root hay không;
- checksum của bytes đã đọc.

Nếu FileService hiện còn thiếu một policy cần thiết cho code-read, bổ sung API ở FileService boundary trong phase này; không nhân bản policy trong tool domain.

### 5.3. Full file và excerpt

Phase 1 chưa có CodeCache, nhưng domain phải đọc đủ nội dung file qua FileService trước khi cắt excerpt. Không dùng API chỉ đọc một đoạn rồi gọi đó là full-file content, vì Phase 2 sẽ cần chuyển chính bytes này vào cache.

Flow:

```text
FileService đọc full file có bounded limit
  -> xác định UTF-8/checksum/total_lines
  -> cắt range
  -> response
```

Nếu file vượt giới hạn full-file của phase, trả lỗi bounded; không trả một phần không được đánh dấu.

## 6. Line range semantics

### 6.1. Quy tắc chuẩn

- Dòng đầu tiên là `1`.
- `start_line == end_line` là một dòng hợp lệ.
- `end_line < start_line` là invalid.
- `start_line == 0` hoặc `end_line == 0` là invalid khi được truyền.
- Range vượt `total_lines` được xử lý nhất quán: khuyến nghị clamp `end_line` vào dòng cuối và trả `truncated=true`; nếu file rỗng, trả range rỗng theo contract rõ ràng.
- Nếu range sau clamp không còn hợp lệ, trả lỗi domain rõ ràng.
- Giới hạn số dòng và response bytes được áp dụng sau validation.

### 6.2. Newline và UTF-8

- Xử lý nhất quán `\n` và file không có newline cuối.
- Không tạo thêm hoặc làm mất newline ngoài contract response.
- Không cắt giữa UTF-8 code point.
- File binary/non-UTF-8 phải trả lỗi `invalid_utf8_or_unsupported_content` hoặc error tương đương; không dùng lossy conversion để che giấu dữ liệu.
- `total_lines` phải được tính từ full content theo một quy tắc được test.

### 6.3. Bounded output

Các giới hạn phải là config/constants tập trung, không lặp ở từng adapter:

```text
MAX_READ_LINES = 300
MAX_READ_RESPONSE_BYTES = 64 KiB
MAX_FULL_FILE_BYTES = cấu hình bounded, nhỏ hơn 500 MB cache capacity
```

Nếu nội dung vượt response limit, trả excerpt bounded với `truncated=true` theo contract; không trả unbounded response. Cần phân biệt:

```text
file bị giới hạn khi load full content -> lỗi, không có response giả
excerpt bị giới hạn khi serialize -> response truncated=true
```

## 7. Checksum và stale semantics

1. `expected_sha256` phải validate format trước khi so sánh.
2. `sha256` response là checksum thực tế của file do FileService đọc.
3. Nếu expected khác actual:
   ```text
   stale_against_expected = true
   ```
4. Không trả lỗi stale mặc định nếu agent vẫn có thể dùng source hiện tại; behavior reject phải là policy/config rõ ràng.
5. Không coi checksum từ search là bằng chứng file hiện tại nếu FileService đã đọc revision khác.
6. Không log hai checksum kèm raw source hoặc secret.

Phase 1 chưa có fingerprint/stat freshness check; đó là Phase 3. Vì vậy tài liệu và test không được claim Phase 1 chống race với external edit.

## 8. Module/API integration

### 8.1. Shared domain

Thêm module export phù hợp dưới `src/modules/tools/mod.rs` và giữ naming theo module hiện tại. `read()` nên nhận dependency `FileService`/context đã tồn tại thay vì tạo service hoặc pool mới.

### 8.2. CLI

Nếu Phase 1 đã mở CLI adapter, adapter chỉ:

```text
parse args
  -> bind project_id từ CLI context
  -> ReadCodeRequest
  -> code_read::read
  -> text/JSON presentation
```

Không gọi `std::fs`, không tự resolve project root, không tự tính checksum và không viết SQL.

Nếu CLI wiring được để Phase 5/6, Phase 1 vẫn phải cung cấp domain API có thể được gọi mà không sửa semantics sau này.

### 8.3. MCP/HTTP

Không đăng ký tool trong Phase 1. Chỉ giữ contract tương thích để Phase 5 gọi được:

- MCP sẽ bind `project_id` từ session.
- HTTP nếu sau này mở phải có auth/project scope riêng.
- Caller không được truyền `project_id` để override context.

## 9. Files dự kiến cần thay đổi

| File | Mục đích |
|---|---|
| `src/modules/tools/code_read.rs` | Shared request/response, validation, FileService read, line slicing |
| `src/modules/tools/mod.rs` | Export module mới |
| `src/modules/files/service.rs` | Chỉ bổ sung bounded/read metadata API nếu contract hiện tại chưa đủ |
| `src/modules/error.rs` hoặc error boundary hiện hành | Dùng/mở rộng shared AppError mapping, không tạo adapter error riêng |
| `tests/code_read.rs` | Domain và FileService integration tests |
| `tests/search_code.rs` hoặc test flow liên quan | Chỉ nếu cần kiểm tra code_search metadata -> code_read contract |
| `docs/code-read/plan.md` | Không cần sửa trừ khi Phase 1 phát hiện thay đổi architecture đã được duyệt |

Tên file cuối cùng phải khớp module layout thực tế; coder cần kiểm tra module declarations trước khi tạo file.

## 10. Test plan

### 10.1. Unit/domain tests

- Parse/default line range.
- Reject zero/descending range.
- Clamp range vượt EOF theo contract.
- Empty file và file không có newline cuối.
- LF/CRLF behavior.
- UTF-8 multibyte không bị cắt giữa code point.
- Response byte/line limit và `truncated`.
- Checksum format và `stale_against_expected`.

### 10.2. FileService integration tests

- Đọc file đúng project root qua FileService.
- Relative path hợp lệ trả đúng content/checksum.
- Absolute path, `..`, NUL/control chars bị reject.
- File ngoài project root/symlink escape không đọc được.
- Excluded/sensitive file theo policy không trả source.
- Project A không đọc path/content của project B.
- File missing/permission/read failure map đúng shared error.
- File vượt full-file limit không bị partial-success.

### 10.3. Agent flow test

Dùng fixture project và production FileService path:

```text
seed project/file qua fixture boundary
-> code_search lấy path/start_line/end_line/sha256
-> tạo ReadCodeRequest với metadata đó
-> code_read trả đúng excerpt và actual sha256
```

Không chèn relation hoặc source row bằng SQL riêng chỉ để test `code_read`.

### 10.4. Negative/security tests

- Request cố truyền project ID không thuộc trusted context.
- Path traversal và absolute path.
- Raw source không xuất hiện trong error/diagnostic.
- Invalid checksum không gây panic hoặc đọc ngoài policy.
- Unbounded line/byte request bị chặn.

## 11. Validation commands

Sau implementation, chạy và ghi exact output/evidence:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1

git diff --check
```

Nếu không tồn tại một test target, ghi `not available` thay vì tự tạo claim PASS. Report riêng:

```text
passed
failed
ignored
not run / blocked
```

Đây là local evidence; không claim remote CI, production SLO hoặc Phase 1 complete nếu chưa pass gate.

## 12. Phase 1 gate / Definition of Done

Phase 1 chỉ được đánh dấu **PASS** khi tất cả điều kiện sau có evidence:

```text
1. Shared code_read domain tồn tại và không phụ thuộc MCP adapter.
2. Mọi disk read đi qua FileService với project_id đã bind.
3. Không có raw filesystem access, root resolution hoặc adapter-specific SQL.
4. Full file được đọc bounded trước khi excerpt được tạo.
5. Line range 1-based/inclusive có semantics được test.
6. UTF-8, newline, empty file và output limits có test.
7. Response trả actual sha256 và stale_against_expected đúng.
8. Path traversal, excluded path, symlink escape và cross-project access bị chặn.
9. Shared error convention được dùng; không tạo lỗi MCP/CLI riêng không cần thiết.
10. `cargo fmt --check`, targeted tests và `git diff --check` có evidence rõ.
11. Không claim TTL, cache hit, watcher update hoặc daemon sharing; các mục đó thuộc phase sau.
```

## 13. Handoff sang Phase 2

Sau khi Phase 1 gate pass, handoff phải cung cấp:

- stable `ReadCodeRequest`/`ReadCodeResponse` contract;
- full-file bytes/checksum từ FileService đủ để CodeCache nhận vào;
- normalized relative path hoặc API chuẩn hóa tương đương;
- bounded file/response limits;
- test fixtures cho hai project có cùng relative path;
- explicit note rằng Phase 1 chưa có cache, TTL, fingerprint hoặc watcher update.

Phase 2 chỉ bắt đầu sau khi contract này ổn định; không sửa adapter để né FileService boundary hoặc trả source trước khi cache insertion được thực hiện.
