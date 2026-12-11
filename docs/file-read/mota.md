# Mô tả thiết kế tool `file_read` (thay thế `Read` / `sed -n` / `head` / `tail`)

> Ngày: 2026-12-10
> Trạng thái: **DESIGN — chưa triển khai**
> Liên quan: `src/modules/tools/code_read.rs`, `src/modules/tools/edit_overlay.rs`, `src/modules/files/path_policy.rs`, `docs/edit-section-cache/mota.md`, `docs/code-grep/plan.md`

---

## 1. Bối cảnh và phân vai tool

ForgeRust cần tách rõ vai trò của từng tool đọc/tìm trong cùng một project sandbox:

| Tool | Vai trò | Nguồn dữ liệu |
| --- | --- | --- |
| `code_search` | Tìm symbol, ngữ nghĩa, quan hệ call/import/test | Committed DB index (`code_index_*`) |
| `code_read` | Đọc thân 1 symbol đã index theo `symbol` / `symbol_key` | `CodeCache` > `FileService` (tương lai có `EditOverlay`) |
| `code_grep` | Tìm exact string / regex / glob / multiline / danh sách file | `EditOverlay` > `Disk` qua `FileService` (không chạm `CodeCache`) |
| `file_read` | Đọc file theo khoảng dòng (`Read` / `sed -n` / `head` / `tail`) | `EditOverlay` > `CodeCache` > `FileService` |

### Lý do tách `file_read` riêng khỏi `code_read`

- Giữ nguyên kỷ luật của `code_read`: chỉ đọc theo `symbol` đã index để agent đi theo symbol graph (`code_search -> code_read`), không lạm dụng đọc dàn trải khi đang điều hướng code.
- `file_read` phục vụ các nhu cầu thực tế mà `code_read` không phủ:
  - Đọc file phi-symbol: `.md`, `.toml`, `.sql`, `.json`, `.yml`, `Dockerfile`, config, migration, test fixture…
  - Đọc vùng ngữ cảnh xung quanh dòng vừa tìm được từ `code_grep`.
  - Đọc file mới tạo (`Created`) hoặc đang sửa (`Modified`) trong `EditWorkspace` sau này khi file chưa có symbol trong committed index.

---

## 2. Kiến trúc đọc và thứ tự ưu tiên

Thứ tự ưu tiên bắt buộc:

```text
EditOverlay > CodeCache > FileService
```

Luồng xử lý chi tiết:

1. **Trusted Project Context:**
   - `project_id` luôn lấy từ trusted bound MCP `Session`, tuyệt đối không nhận `project_id` hay `root` từ caller.
   - `workspace_id` lấy từ server-side `Session` (hiện mặc định `None` với `NoopEditOverlay`; để ngỏ cho `EditWorkspace` sau này).
2. **Path Normalization & Security Check (luôn chạy đầu tiên):**
   - Chuẩn hóa relative path (`normalize_path`), chặn absolute path, `..`, ký tự control/NUL, symlink thoát root.
   - Kiểm tra **hard denylist** (`path_policy::is_denied_path`: `.git`, `.env`, `.env.*`, `id_rsa`, `id_ed25519`, `id_ecdsa`, `id_dsa`, `.pem`, `.key`, `.p12`, `.pfx`, `.jks`).
   - Kiểm tra `files.path_matches_exclude(project_id, &path)` theo chính sách project.
   - Denylist và exclude luôn chặn trước khi tra `EditOverlay`, `CodeCache`, hay `FileService`.
3. **Nhánh `EditOverlay` (khi `include_overlay == true`):**
   - Gọi `overlay.snapshot(project_id, workspace_id)` (dùng lại `EditOverlaySource` trong `src/modules/tools/edit_overlay.rs`).
   - Nếu path có entry:
     - `StagedEntry::Deleted` → trả lỗi `file_not_found` (ẩn file trên đĩa).
     - `StagedEntry::Modified { content, staged_sha256, .. }` hoặc `StagedEntry::Created { content, staged_sha256 }` → đọc và cắt dòng trực tiếp từ `Arc<[u8]>`, **tuyệt đối không ghi vào `CodeCache`**, trả `source: "edit_overlay"`, `dirty: true`, `sha256: staged_sha256`.
4. **Nhánh `CodeCache` > `FileService` (khi không có overlay hoặc `include_overlay == false`):**
   - Tái sử dụng trực tiếp hạ tầng `CodeCache` (key `(project_id, normalized_relative_path)`, fingerprint validation, TTL, bounded LRU) và `FileService::read_file_bounded` hiện có trong `src/modules/tools/code_read.rs`.
   - Trả `source: "code_cache"` (hoặc `"disk"` / `"file_service_cache"` theo contract thống nhất), `dirty: false`.
   - Không yêu cầu file phải có trong `code_index_files` (khác với `code_read`).

---

## 3. Contract đầu vào (Input Schema)

Thay thế gọn các lệnh `Read`, `sed -n 'a,bp'`, `head -n N`, `tail -n N`:

| Field | Kiểu | Mặc định | Ràng buộc / Ý nghĩa |
| --- | --- | --- | --- |
| `path` | `string` (bắt buộc) | — | Relative path trong project (`1..=512` ký tự, không `/` đầu, không `..`). |
| `start_line` | `integer \| null` | `1` | Dòng bắt đầu (1-indexed, `>= 1`). Không dùng chung với `tail_lines`. |
| `end_line` | `integer \| null` | `null` | Dòng kết thúc (1-indexed, `>= start_line`). Nếu bỏ trống, đọc tối đa `max_lines` dòng từ `start_line`. Không dùng chung với `tail_lines`. |
| `max_lines` | `integer` | `200` | Số dòng tối đa trả về (`1..=400`), chống nổ context khi caller không truyền `end_line`. |
| `tail_lines` | `integer \| null` | `null` | Đọc `N` dòng cuối file (`1..=400`), tương đương `tail -n N`. Loại trừ lẫn nhau với `start_line` và `end_line`. |
| `max_columns` | `integer` | `240` | Độ dài tối đa mỗi dòng theo ký tự UTF-8 (`40..=2000`), cắt an toàn kèm `…` để tránh file minified/base64 làm tràn token. |
| `line_numbers` | `boolean` | `true` | Gắn prefix số dòng (`{line}: ` hoặc định dạng thống nhất) để agent đối chiếu trực tiếp với `code_grep` và chuẩn bị cho patch/edit sau này. |
| `expected_sha256` | `string \| null` | `null` | Checksum `sha256:<64 hex>` để xác minh file chưa thay đổi kể từ lần `code_grep`/`file_read` trước. |
| `include_overlay` | `boolean` | `true` | Có ưu tiên đọc từ `EditOverlay` hay bỏ qua để xem bản đĩa (`false`). |

### Quy tắc validation

- `additionalProperties: false` (chặn mọi property lạ, đặc biệt là `project_id`, `root`, `workspace_id`).
- `tail_lines` truyền đồng thời với `start_line` hoặc `end_line` → lỗi `invalid_request`.
- `end_line < start_line` → lỗi `invalid_request`.
- Khoảng `end_line - start_line + 1 > max_lines` → tự cắt theo `max_lines` và đánh dấu `truncated: true` (hoặc reject nếu vượt trần cứng, cần chốt rõ ở Phase 1).
- `start_line > total_lines` (với file không rỗng) → lỗi `invalid_range` (hoặc trả rỗng rõ ràng; nên thống nhất với `code_read::resolve_range`).

---

## 4. Contract đầu ra (Output Format)

```json
{
  "project_id": 10,
  "workspace_id": null,
  "path": "Cargo.toml",
  "start_line": 1,
  "end_line": 40,
  "total_lines": 96,
  "sha256": "sha256:...",
  "source": "code_cache",
  "dirty": false,
  "truncated": true,
  "lines_truncated": 0,
  "stale_against_expected": false,
  "content": "1: [package]\n2: name = \"forgerust\"\n..."
}
```

### Ý nghĩa các trường chính

- `source`: `"edit_overlay"` | `"code_cache"` | `"disk"` (cho biết rõ dữ liệu đến từ overlay hay bản đã commit/đĩa).
- `dirty`: `true` khi đọc từ `edit_overlay`, `false` khi đọc bản đĩa/cache.
- `truncated`: `true` nếu số dòng bị cắt bởi `max_lines` hoặc tổng payload bị cắt bởi `MAX_READ_RESPONSE_BYTES`.
- `lines_truncated`: số dòng trong đoạn trả về bị cắt bớt chiều ngang do vượt `max_columns`.
- `stale_against_expected`: `true` nếu `expected_sha256` được truyền và khác `sha256` thực tế (hoặc tùy policy có thể fail closed nếu cần strict mode).

---

## 5. Ranh giới bảo mật, hiệu năng và vận hành

1. **Sandbox & Project Isolation:**
   - Bound stdio only; không expose qua HTTP unbound.
   - `project_id` luôn lấy từ `Session.project_id`, không bao giờ nhận từ request args.
   - Mọi thao tác đĩa đi qua `FileService` và `path_policy` (no-follow symlink, root confinement).
2. **Hard Denylist:**
   - `.git`, `.env`, `.env.*`, `id_rsa`, `id_ed25519`, `id_ecdsa`, `id_dsa`, `.pem`, `.key`, `.p12`, `.pfx`, `.jks` luôn bị từ chối với mã `denied_path`, kể cả khi có trong overlay hay cache.
3. **Chống DoS / tràn token:**
   - Phát hiện binary (byte `\x00`) và trả lỗi riêng `binary_file` thay vì lỗi UTF-8 chung chung.
   - Giới hạn kích thước file đọc (`MAX_FULL_FILE_BYTES`, hiện tại theo `code_read`).
   - Giới hạn số dòng (`max_lines <= 400`), độ dài dòng (`max_columns`), và tổng bytes response (`MAX_READ_RESPONSE_BYTES`).
4. **Tách biệt `CodeCache` và `EditOverlay`:**
   - Đọc từ `EditOverlay` **không bao giờ** insert, update, hoặc evict entry trong `CodeCache`.
   - Đọc bản đĩa dùng chung `CodeCache` với `code_read` để tránh đọc lại file nóng.
5. **Mã lỗi chuẩn hóa (`file_read_error`):**
   - `invalid_request`, `invalid_path`, `denied_path`, `excluded_path`, `file_not_found`, `file_too_large`, `binary_file`, `invalid_utf8`, `invalid_range`, `invalid_checksum`, `project_context_required`, `filesystem_unavailable`, `internal_error`.
   - Không leak absolute path, stack trace, hay nội dung file trong thông báo lỗi.
6. **Audit & Telemetry:**
   - Structured log bounded: `project_id`, `workspace_id`, `start_line`, `end_line`, `total_lines`, `source`, `dirty`, `truncated`, `elapsed_ms`, `outcome`.
   - Không log nội dung file, raw secret path, hoặc absolute root.

---

## 6. Điểm mở sẵn cho `EditWorkspace` (tương lai)

- Không cần triển khai `EditWorkspace` ngay lúc này.
- `file_read` nhận `overlay: &dyn EditOverlaySource` và `workspace_id: Option<&str>` giống hệt `code_grep`.
- Hiện tại MCP `Session` đã gắn sẵn `edit_overlay: Arc<dyn EditOverlaySource>` (mặc định `NoopEditOverlay`).
- Khi `EditWorkspace` được triển khai sau này:
  - Chỉ cần nối implementation `EditOverlaySource` thật vào `Session`.
  - `file_read` tự động đọc được file `Modified` / `Created`, ẩn file `Deleted`, và hỗ trợ `include_overlay: false` để đối chiếu bản đĩa gốc mà **không cần đổi MCP schema hay logic domain**.

---

## 7. Đề xuất lộ trình triển khai (khi bắt đầu làm)

### Phase 1 — Core domain `file_read`
- Tạo `src/modules/tools/file_read.rs` và export trong `src/modules/tools/mod.rs`.
- Tái sử dụng `CodeCache`, `FileService`, `path_policy::is_denied_path`, `EditOverlaySource`.
- Implement đầy đủ: `start_line`, `end_line`, `max_lines`, `tail_lines`, `max_columns`, `line_numbers`, `expected_sha256`, `include_overlay`, binary detection, hard denylist.
- Unit + production integration tests:
  - Đọc đầu file, giữa file (`sed -n`), cuối file (`tail -n`), cắt dòng dài, binary file, denylist, traversal, project isolation.
  - Mock `EditOverlaySource` cho cả 3 trạng thái `Modified`, `Created`, `Deleted` + `include_overlay: false`.
  - Chứng minh overlay hit không insert/evict/update `CodeCache`, trong khi disk read tận dụng `CodeCache` bình thường.

### Phase 2 — Tích hợp MCP Server & Handoff
- Đăng ký `ToolCapability::FileRead`, `ToolHandler::FileRead`, descriptor `file_read`, persistence projection và CLI allowlist (bound stdio only, loại khỏi HTTP).
- Mapping lỗi `file_read_error` và audit redaction test.
- Production E2E test: `code_grep -> file_read` (dùng `path` + `line` + `expected_sha256`), security matrix, và observable `CodeCache` behavior.
- Cập nhật `CLAUDE.md` bổ sung hướng dẫn sử dụng `file_read` cho file phi-symbol / đọc theo dòng thay cho `sed -n` / `head` / `tail`.
- Full disposable-schema all-target regression.
