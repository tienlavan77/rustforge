# Kế hoạch triển khai MCP tool `code_grep` (tương thích `EditCache` / Edit Session)

> Trạng thái: Kế hoạch thiết kế & triển khai.
> Tài liệu liên quan: `docs/edit-section-cache/mota.md`.
> Mục tiêu: Cung cấp năng lực tìm kiếm toàn văn/regex nhanh như `rg` (ripgrep) nhưng **nằm hoàn toàn dưới sự giám sát của ForgeRust** (project sandbox, path/symlink policy, secret denylist, output bounds, audit/metrics) và **sẵn sàng đọc xuyên qua `EditCache` / `EditWorkspace` overlay** khi tính năng Edit Session được triển khai.

---

## 1. Động cơ & Vai trò trong bộ công cụ ForgeRust

| Tool | Vai trò chính | Nguồn dữ liệu |
| --- | --- | --- |
| `code_search` | Tìm theo ngữ nghĩa/symbol, truy vết `callers`/`callees`/`imports`/`tests` (`include_related`). | Database index đã commit (`code_index_files`, `code_index_symbols`). Không trộn staged content. |
| `code_grep` | Tìm chuỗi chính xác (`-F`), regex, nguyên từ (`-w`), file config/SQL/comment/docs, file mới sửa chưa kịp index hoặc đang nằm trong `EditWorkspace`. | `EditWorkspace` overlay (nếu có) > Disk thông qua `FileService` boundary (OS page cache). |
| `code_read` | Đọc gọn trọn thân symbol đã định vị, dùng `CodeCache` (500 MiB LRU) + kiểm chứng checksum. | `EditWorkspace` overlay (tương lai) > `CodeCache` > `FileService`. |

**Quy tắc tách cache (cốt lõi):**
- **`CodeCache` (shared, 500 MiB LRU)** chỉ phục vụ `code_read` cho file đã commit trên đĩa. `code_grep` **không insert** file quét được vào `CodeCache` để tránh:
  1. Cache thrashing (quét toàn repo đẩy văng các file nóng đang đọc bằng `code_read`).
  2. Tranh chấp `Mutex<CodeCacheState>` khi duyệt đa luồng.
  3. Tính `sha256` và `line_offsets` thừa cho hàng nghìn file không có match.
- **`EditCache` / `EditWorkspace` (riêng theo `(project_id, workspace_id)`)** chỉ chứa tập file nhỏ đang được chỉnh sửa (`Modified`, `Created`, `Deleted`). `code_grep` đọc overlay trực tiếp từ `Arc<[u8]>` trong RAM qua `grep-searcher::Searcher::search_slice`.

---

## 2. Kiến trúc tổng thể & Virtual View

```text
MCP Client (Claude / Codex / Agent)
        │
        ▼
src/modules/mcp/server.rs  (bound stdio Session.project_id, ToolRegistry)
        │
        ▼
src/modules/tools/code_grep.rs
        │
        ├── 1. Validate request (pattern, path, glob, limits, case_mode, context_lines)
        ├── 2. Resolve project root + security boundary qua FileService / path_policy
        ├── 3. Snapshot EditOverlay (nếu session đang gắn EditWorkspace) -> lock 1 lần, clone Arc<[u8]>
        │
        ▼
   Grep Engine (ignore + grep-regex + grep-searcher)
        │
        ├── Duyệt cây đĩa (ignore::WalkBuilder, tôn trọng .gitignore + denylist bảo mật):
        │     ├── path thuộc overlay.deleted  ──▶ bỏ qua
        │     ├── path thuộc overlay.modified ──▶ search_slice(&matcher, &staged_bytes) -> source = "edit_overlay"
        │     └── path không dirty            ──▶ search_path(&matcher, &disk_path)     -> source = "disk"
        │
        ├── Duyệt overlay.created (lọc theo path prefix + glob + denylist):
        │     └── search_slice(&matcher, &created_bytes)                                -> source = "edit_overlay"
        │
        └── 4. (Tùy chọn, nhẹ) Enrich metadata cho tập file có match:
              └── Tra `code_index_symbols` theo `(project_id, path, line)` để gắn gợi ý `symbol_key`
                  (chỉ cho source = "disk" và số match nhỏ, giúp agent handoff thẳng sang `code_read`).
```

### 2.1. Trait/Abstraction cho `EditOverlay` (sẵn sàng cho tương lai)

Định nghĩa một trait nhẹ ngay từ đầu để `code_grep` không bị coupling vào implementation cụ thể của `EditCache`:

```rust
pub enum StagedEntry {
    Modified {
        content: Arc<[u8]>,
        base_sha256: String,
        staged_sha256: String,
    },
    Created {
        content: Arc<[u8]>,
        staged_sha256: String,
    },
    Deleted,
}

#[derive(Default, Clone)]
pub struct OverlaySnapshot {
    pub workspace_id: Option<String>,
    pub entries: HashMap<String, StagedEntry>, // key = normalized_relative_path
}

pub trait EditOverlaySource: Send + Sync {
    fn snapshot(&self, project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot;
}
```

- **Phase hiện tại (chưa có Edit Session):** dùng `NoopEditOverlay` trả về `OverlaySnapshot::default()` (zero-cost, `entries.is_empty()`).
- **Phase Edit Session (theo `docs/edit-section-cache/mota.md`):** truyền `Arc<EditCache>` implement `EditOverlaySource` vào `Session` / `AppState`. Không phải viết lại engine của `code_grep`.

---

## 3. Hợp đồng MCP Tool (`code_grep`)

### 3.1. Quyền & phạm vi
- Chỉ đăng ký cho MCP stdio session đã bind `project_id` (cùng nhóm với `code_search` và `code_read`, không mở ở `phase1_tool_descriptors()` HTTP khi chưa có bound project).
- **Không chấp nhận `project_id` từ caller** (`additionalProperties: false`). Mọi giới hạn lấy từ trusted `Session.project_id`.
- Có thể bật/tắt động qua `ToolRegistry` hiện có giống các tool khác.

### 3.2. Input Schema & Mô tả chi tiết tham số (Đầy đủ tính năng tương đương `rg`)

Mục tiêu: **cơ bản `rg` có gì thì `code_grep` hỗ trợ đầy đủ nhóm tính năng đó** (tìm regex/literal, multi-pattern, invert, only-matching, multiline, context `-A/-B/-C`, lọc file `-g`/`--iglob`/`-t`/`-T`/`--max-depth`/`--max-filesize`, chế độ `-l`/`--files-without-match`/`-c`/`--count-matches`/`--files`, sort, stats), nhưng toàn bộ đều chạy trong sandbox và giới hạn tài nguyên của ForgeRust.

```json
{
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "mode": {
      "type": "string",
      "enum": [
        "matches",
        "files_with_matches",
        "files_without_match",
        "count",
        "count_matches",
        "files"
      ]
    },
    "pattern": { "type": ["string", "null"], "minLength": 1, "maxLength": 512 },
    "patterns": {
      "type": ["array", "null"],
      "minItems": 1,
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 512 }
    },
    "fixed_strings": { "type": "boolean" },
    "case_mode": { "type": "string", "enum": ["smart", "sensitive", "insensitive"] },
    "word": { "type": "boolean" },
    "line_regexp": { "type": "boolean" },
    "invert_match": { "type": "boolean" },
    "only_matching": { "type": "boolean" },
    "multiline": { "type": "boolean" },
    "multiline_dotall": { "type": "boolean" },
    "crlf": { "type": "boolean" },

    "path": { "type": ["string", "null"], "maxLength": 512 },
    "paths": {
      "type": ["array", "null"],
      "minItems": 1,
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 512 }
    },
    "glob": {
      "type": ["array", "null"],
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 128 }
    },
    "iglob": {
      "type": ["array", "null"],
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 128 }
    },
    "file_type": {
      "type": ["array", "null"],
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 64 }
    },
    "type_not": {
      "type": ["array", "null"],
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 64 }
    },
    "max_depth": { "type": ["integer", "null"], "minimum": 1, "maximum": 32 },
    "max_filesize": { "type": ["integer", "null"], "minimum": 1, "maximum": 10485760 },
    "include_hidden": { "type": "boolean" },
    "respect_gitignore": { "type": "boolean" },

    "context_lines": { "type": "integer", "minimum": 0, "maximum": 10 },
    "before_context": { "type": ["integer", "null"], "minimum": 0, "maximum": 10 },
    "after_context": { "type": ["integer", "null"], "minimum": 0, "maximum": 10 },

    "limit": { "type": "integer", "minimum": 1, "maximum": 500 },
    "max_per_file": { "type": "integer", "minimum": 1, "maximum": 100 },
    "max_columns": { "type": "integer", "minimum": 40, "maximum": 2000 },
    "sort": { "type": "string", "enum": ["path", "modified", "none"] },
    "sort_desc": { "type": "boolean" },
    "stats": { "type": "boolean" },

    "include_overlay": { "type": "boolean" },
    "include_symbols": { "type": "boolean" }
  }
}
```

> **Quy tắc bắt buộc có điều kiện:**
> - Khi `mode != "files"` (mặc định `"matches"`): bắt buộc phải có `pattern` hoặc `patterns` (không đồng thời cả hai).
> - Khi `mode == "files"` (tương đương `rg --files`): không cần `pattern`/`patterns` (nếu truyền sẽ báo `invalid_request`).
> - `path` và `paths` loại trừ lẫn nhau (chỉ dùng một trong hai).

---

#### Nhóm 1 — Chế độ tìm kiếm & đầu ra (Modes)

| Tham số | Kiểu | Mặc định | Tương đương `rg` | Mô tả |
| --- | --- | --- | --- | --- |
| `mode` | enum | `"matches"` | — | Chọn chế độ hoạt động: |
| | `"matches"` | | mặc định (`rg -n`) | Trả từng dòng khớp kèm số dòng, cột, nội dung và context. |
| | `"files_with_matches"` | | `-l` / `--files-with-matches` | Chỉ trả danh sách file có ít nhất 1 match. |
| | `"files_without_match"` | | `--files-without-match` | Chỉ trả danh sách file **không** chứa match nào. |
| | `"count"` | | `-c` / `--count` | Trả số **dòng** khớp trên mỗi file. |
| | `"count_matches"` | | `--count-matches` | Trả tổng số **lần khớp** (kể cả nhiều match trên cùng 1 dòng) trên mỗi file. |
| | `"files"` | | `--files` | Chỉ liệt kê file hợp lệ theo `path`/`glob`/`file_type`/`EditOverlay` mà không đọc nội dung. |

---

#### Nhóm 2 — So khớp Pattern (Pattern Matching)

| Tham số | Kiểu | Mặc định | Tương đương `rg` | Mô tả & Quy tắc kiểm tra |
| --- | --- | --- | --- | --- |
| `pattern` | `string \| null` (1..512) | `null` | `<PATTERN>` | Một regex Rust (hoặc literal nếu `fixed_strings: true`). Từ chối regex lỗi cú pháp hoặc vượt `size_limit`. |
| `patterns` | `string[] \| null` (1..16) | `null` | `-e P1 -e P2` | Nhiều pattern ghép OR trong một lượt quét (dùng `RegexMatcherBuilder::build_many` hoặc `build_literals`). Không dùng cùng lúc với `pattern`. |
| `fixed_strings` | `boolean` | `false` | `-F` / `--fixed-strings` | Coi `pattern`/`patterns` là chuỗi văn bản chính xác, không hiểu ký tự regex (`.`, `(`, `[`, `*`, `?`, `+`). |
| `case_mode` | `"smart"` \| `"sensitive"` \| `"insensitive"` | `"smart"` | `-S` / `-s` / `-i` | `"smart"`: ignore case khi toàn bộ pattern là chữ thường, có chữ HOA thì phân biệt. `"sensitive"`: luôn phân biệt. `"insensitive"`: luôn bỏ qua hoa/thường. |
| `word` | `boolean` | `false` | `-w` / `--word-regexp` | Chỉ khớp nguyên từ (`\b...\b`). |
| `line_regexp` | `boolean` | `false` | `-x` / `--line-regexp` | Chỉ khớp khi toàn bộ dòng khớp với pattern (`^...$`). |
| `invert_match` | `boolean` | `false` | `-v` / `--invert-match` | Trả các dòng **không** khớp pattern (hỗ trợ qua `SearcherBuilder::invert_match(true)`). |
| `only_matching` | `boolean` | `false` | `-o` / `--only-matching` | Chỉ trả phần chuỗi con khớp (mảng `matched_substrings` hoặc từng match) thay vì cả dòng. |
| `multiline` | `boolean` | `false` | `-U` / `--multiline` | Cho phép pattern khớp xuyên nhiều dòng (`SearcherBuilder::multi_line(true)`). Vẫn bị giới hạn bởi regex `size_limit`, `max_filesize` và timeout `5s`. |
| `multiline_dotall` | `boolean` | `false` | `--multiline-dotall` | Khi `multiline: true`, cho phép `.` khớp cả `\n`. |
| `crlf` | `boolean` | `false` | `--crlf` | Coi `\r\n` là ký tự kết thúc dòng (hữu ích cho file Windows line-ending). |

---

#### Nhóm 3 — Chọn phạm vi & Lọc file (File Filtering)

| Tham số | Kiểu | Mặc định | Tương đương `rg` | Mô tả & Quy tắc kiểm tra |
| --- | --- | --- | --- | --- |
| `path` | `string \| null` (max 512) | `null` (project root) | `<PATH>` | 1 file hoặc 1 thư mục tương đối trong project. Validate qua `FileService`/`path_policy` (cấm `/`, `..`, null/control char, symlink ngoài root). |
| `paths` | `string[] \| null` (1..16) | `null` | `<PATH1> <PATH2>` | Nhiều file/thư mục tương đối trong cùng lượt quét. Mỗi phần tử đều qua `path_policy`. Không dùng cùng lúc với `path`. |
| `glob` | `string[] \| null` (max 16) | `null` | `-g` / `--glob` | Include/exclude glob phân biệt hoa/thường (`["*.rs", "!tests/**"]`) qua `ignore::overrides::OverrideBuilder`. Không thể ghi đè security denylist. |
| `iglob` | `string[] \| null` (max 16) | `null` | `--iglob` | Như `glob` nhưng không phân biệt hoa/thường (ví dụ `["readme*"]`). |
| `file_type` | `string[] \| null` (max 16) | `null` | `-t` / `--type` | Chỉ tìm trong các loại file chuẩn của `ignore::types::TypesBuilder::add_defaults()` (ví dụ `["rust", "ts", "sql", "md"]`). |
| `type_not` | `string[] \| null` (max 16) | `null` | `-T` / `--type-not` | Loại trừ các loại file theo chuẩn `ignore::types` (ví dụ `["lock", "json", "svg"]`). |
| `max_depth` | `integer \| null` (1..32) | `null` (không giới hạn) | `--max-depth` | Độ sâu thư mục tối đa tính từ `path` / project root (`WalkBuilder::max_depth`). |
| `max_filesize` | `integer \| null` (bytes, max 10 MiB) | `2 MiB` | `--max-filesize` | Bỏ qua file lớn hơn ngưỡng này (cả trên đĩa lẫn `EditOverlay`). Trần cứng server là `10 MiB`. |
| `include_hidden` | `boolean` | `false` | `--hidden` | Cho phép duyệt file/thư mục ẩn bắt đầu bằng `.` (ví dụ `.github/`, `.claude/`). **Vẫn bị chặn** bởi security denylist (`.git/`, `.env*`, `*.key`, `*.pem`). |
| `respect_gitignore` | `boolean` | `true` | ngược của `--no-ignore` | Khi `true`, tôn trọng `.gitignore`, `.ignore`, `.rgignore`. Khi `false`, cho phép quét cả file bị gitignore (ví dụ file generated/build log) nhưng **vẫn bắt buộc giữ** security denylist, `max_filesize`, `limit` và timeout. |

---

#### Nhóm 4 — Ngữ cảnh dòng (Context)

| Tham số | Kiểu | Mặc định | Tương đương `rg` | Mô tả |
| --- | --- | --- | --- | --- |
| `context_lines` | `integer` (0..10) | `0` | `-C <N>` | Số dòng trước và sau mỗi match (chỉ áp dụng cho `mode == "matches"`). |
| `before_context` | `integer \| null` (0..10) | `null` | `-B <N>` | Số dòng trước match; nếu đặt sẽ ghi đè `context_lines` cho phía trước. |
| `after_context` | `integer \| null` (0..10) | `null` | `-A <N>` | Số dòng sau match; nếu đặt sẽ ghi đè `context_lines` cho phía sau. |

---

#### Nhóm 5 — Giới hạn, Sắp xếp & Thống kê (Bounds, Sorting, Stats)

| Tham số | Kiểu | Mặc định | Tương đương `rg` | Mô tả |
| --- | --- | --- | --- | --- |
| `limit` | `integer` (1..500) | `50` | dừng sớm tổng kết quả | Số lượng tối đa item trả về (`matches` với `mode: "matches"`, hoặc `files` với các mode còn lại). Chạm trần -> `truncated: true` và dừng quét sớm. |
| `max_per_file` | `integer` (1..100) | `10` | `-m` / `--max-count` | Số dòng match tối đa lấy trên mỗi file (áp dụng cho `mode: "matches"`). |
| `max_columns` | `integer` (40..2000) | `240` | `-M` / `--max-columns` | Độ dài tối đa (ký tự UTF-8) của mỗi dòng trả về; dòng dài hơn (minified/bundle) bị cắt gọn quanh vị trí match kèm `…` và `line_truncated: true`. |
| `sort` | `"path"` \| `"modified"` \| `"none"` | `"path"` | `--sort` | `"path"`: sort tăng dần theo đường dẫn (deterministic cho test & agent). `"modified"`: theo mtime (entry `edit_overlay` luôn được xem là mới nhất). `"none"`: theo thứ tự quét, nhanh nhất. |
| `sort_desc` | `boolean` | `false` | `--sortr` | Đảo chiều sắp xếp (ví dụ `sort: "modified", sort_desc: true` để xem file mới sửa nhất trước). |
| `stats` | `boolean` | `false` | `--stats` | Khi `true`, trả thêm block `stats` (`files_scanned`, `files_matched`, `bytes_searched`, `overlay_files_scanned`, `elapsed_ms`). |

---

#### Nhóm 6 — Tham số riêng của ForgeRust (Edit Session & Index Handoff)

| Tham số | Kiểu | Mặc định | Mô tả |
| --- | --- | --- | --- |
| `include_overlay` | `boolean` | `true` | Khi `true` và session có active `EditWorkspace`, đọc xuyên qua overlay (`Modified`/`Created` đè lên đĩa, `Deleted` bị ẩn). Khi `false`, chỉ quét bản gốc trên đĩa để so sánh trước/sau patch. |
| `include_symbols` | `boolean` | `true` | Khi `true` và `mode == "matches"` (số match `<= 50`), batch-tra `code_index_symbols` để gắn gợi ý `symbol_key` cho các match `source == "disk"`, giúp agent gọi thẳng `code_read(path, symbol_key, expected_sha256)`. |

---

#### Các tính năng `rg` cố ý KHÔNG mở (Bảo mật & Sandbox)
- **`project_id` / `root` / absolute path**: cấm tuyệt đối — luôn lấy từ trusted `Session.project_id`.
- **`--follow` (`-L`)**: luôn `false` — tránh theo symlink thoát khỏi project root.
- **`--pre` (preprocessor command)**: cấm — tránh command execution qua shell.
- **`-z` / `--search-zip`**: chưa mở ở Phase 1 — tránh nguy cơ zip bomb và giải nén tốn RAM.
- **`--replace` (`-r`)**: không sửa file trong `code_grep` — mọi chỉnh sửa phải đi qua công cụ `EditWorkspace` / `FileService`.
- **Bypass security denylist**: ngay cả khi `include_hidden: true` hoặc `respect_gitignore: false`, `.git/`, `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `id_rsa`, `id_ed25519` vẫn **luôn bị chặn**.

#### Lưu ý validator & Ví dụ gọi thực tế
- **`valid_arguments` trong `src/modules/mcp/server.rs`**: mở rộng hỗ trợ `Value::Array` (`minItems`, `maxItems`, `items.type == "string"`, `items.minLength`, `items.maxLength`) và union type `["array", "null"]` / `["integer", "null"]`.
- **Ví dụ 1 — Liệt kê file Rust (thay `rg --files -t rust`):**
  ```json
  { "mode": "files", "file_type": ["rust"], "path": "src" }
  ```
- **Ví dụ 2 — Tìm chuỗi chính xác kèm ngữ cảnh (thay `rg -n -F -C 2 -g '!tests/**'`):**
  ```json
  {
    "pattern": "CodeCacheKey {",
    "fixed_strings": true,
    "glob": ["*.rs", "!tests/**"],
    "context_lines": 2
  }
  ```
- **Ví dụ 3 — Tìm nhiều pattern + multiline + đếm theo file (thay `rg -c -U -e ... -e ...`):**
  ```json
  {
    "mode": "count",
    "patterns": ["fn\\s+search\\(", "fn\\s+read\\("],
    "multiline": true,
    "sort": "path"
  }
  ```
- **Ví dụ 4 — Tìm file KHÔNG chứa header license (thay `rg --files-without-match`):**
  ```json
  {
    "mode": "files_without_match",
    "pattern": "SPDX-License-Identifier",
    "file_type": ["rust"]
  }
  ```
- **Ví dụ 5 — So sánh với bản đĩa gốc khi đang có Edit Session:**
  ```json
  {
    "pattern": "EditOverlaySource",
    "path": "src/modules/tools",
    "include_overlay": false
  }
  ```

#### Mã lỗi chuẩn hóa (`code_grep_error`)
- `invalid_request`: thiếu `pattern`/`patterns` khi `mode != "files"`, hoặc truyền đồng thời `pattern` & `patterns`, hoặc truyền đồng thời `path` & `paths`.
- `invalid_pattern`: regex lỗi cú pháp hoặc vượt `size_limit` / `dfa_size_limit`.
- `invalid_path`: `path`/`paths` rỗng, absolute path, path traversal (`..`), hoặc symlink thoát root.
- `denied_path`: `path`/`paths` trỏ trực tiếp vào file/thư mục thuộc security denylist (`.git`, `.env`, `*.key`, ...).
- `invalid_glob`: cú pháp glob trong `glob`/`iglob` không hợp lệ.
- `invalid_file_type`: tên type trong `file_type`/`type_not` không tồn tại trong `ignore::types`.
- `search_timeout`: quá thời gian tối đa (`5s`), gợi ý thu hẹp `path`, `glob`, hoặc `file_type`.
- `project_context_required`: gọi `code_grep` trên session chưa bind `project_id`.

### 3.3. Output Format

Khi `mode == "matches"` (mặc định):
```json
{
  "project_id": 10,
  "workspace_id": null,
  "mode": "matches",
  "pattern": "CodeCacheKey",
  "truncated": false,
  "files_scanned": 142,
  "files_matched": 3,
  "total_matches": 7,
  "matches": [
    {
      "path": "src/modules/tools/code_read.rs",
      "line": 62,
      "column": 12,
      "text": "pub struct CodeCacheKey {",
      "matched_substrings": ["CodeCacheKey"],
      "line_truncated": false,
      "context_before": ["#[derive(Debug, Clone, PartialEq, Eq, Hash)]"],
      "context_after": ["    pub project_id: u64,"],
      "source": "disk",
      "dirty": false,
      "symbol_key": "src/modules/tools/code_read.rs::CodeCacheKey"
    }
  ],
  "stats": null
}
```

Khi `mode` là `"files_with_matches"`, `"files_without_match"`, `"count"`, `"count_matches"`, hoặc `"files"`:
- Trả mảng `files: [{ path, source, dirty, match_count }]` (`match_count` là `null` với `"files"` / `"files_without_match"` / `"files_with_matches"`, là số dòng khớp với `"count"`, hoặc tổng số lần khớp với `"count_matches"`), không trả `matches`.
- Khi `stats: true`, trường `stats` chứa `{ files_scanned, files_matched, bytes_searched, overlay_files_scanned, elapsed_ms }`.

---

## 4. Chính sách bảo mật & Giám sát của ForgeRust

Mọi invariant sau phải được ép buộc ở tầng server (không thể bị override bởi tham số tool):

1. **Project Root Sandbox:**
   - Lấy `root_path` của `Session.project_id` qua `FileService` (tái sử dụng `path_policy::resolve`).
   - Nếu caller truyền `path`, validate cấm absolute path, cấm `..`, cấm ký tự control/null, và canonicalize phải nằm trong `root`.
   - `WalkBuilder::follow_links(false)` mặc định; nếu gặp symlink thì không theo ra ngoài `root`.
2. **Denylist bảo mật cứng (Secret / VCS protection):**
   - Luôn loại trừ `.git/`, `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `id_rsa`, `id_ed25519` ngay cả khi file không nằm trong `.gitignore`.
   - Danh sách denylist quản lý tập trung trong `src/modules/files/path_policy.rs` để dùng chung giữa `FileService`, `code_grep`, và `EditCache` sau này.
3. **Chống DoS / nổ context:**
   - Giới hạn kích thước regex: `RegexMatcherBuilder::size_limit(10 * 1024 * 1024)` và `dfa_size_limit`.
   - Giới hạn kích thước 1 file quét: bỏ qua file lớn hơn ngưỡng (ví dụ `2 MiB`) và bỏ qua file binary (`BinaryDetection::quit(b'\x00')`).
   - Giới hạn độ dài 1 dòng trả về (`max_columns = 240` chars, cắt kèm `…`) để tránh file minified/bundle làm tràn token.
   - Giới hạn tổng kết quả (`limit` default `50`, max `200`; `max_per_file` default `10`, max `50`) và dừng sớm (`Sink` trả `Ok(false)` / `AtomicBool` cancel) khi chạm trần.
   - Timeout cứng (ví dụ `5s`) chạy trên `tokio::task::spawn_blocking` để không block runtime async.
4. **Sắp xếp deterministic:**
   - Kết quả luôn sort theo `(path ASC, line ASC, column ASC)` trước khi cắt theo `limit` (hoặc thu thập có thứ tự) để output ổn định cho test và agent.
5. **Audit & Telemetry:**
   - Ghi structured log bằng `tracing` (`project_id`, `workspace_id`, `pattern_len`, `files_scanned`, `total_matches`, `truncated`, `elapsed_ms`, `overlay_hits`) — không log nội dung file nhạy cảm.

---

## 5. Dependencies & Thay đổi cấu trúc code

### 5.1. Crates bổ sung vào `Cargo.toml`
Dùng bộ crate chính chủ từ hệ sinh thái ripgrep (BurntSushi), nhẹ, không phụ thuộc binary `rg` bên ngoài:
- `ignore = "0.4"` — duyệt thư mục tôn trọng `.gitignore`, lọc glob, bỏ qua hidden.
- `grep-regex = "0.1"` — biên dịch regex / fixed-strings / smart-case / word boundary.
- `grep-searcher = "0.1"` — engine quét dòng có context (`-B`/`-A`/`-C`), `BinaryDetection`, hỗ trợ cả `search_path` và `search_slice`.

### 5.2. Các file cần tạo / cập nhật
1. **`Cargo.toml`**: thêm `ignore`, `grep-regex`, `grep-searcher`.
2. **`src/modules/files/path_policy.rs`**:
   - Bổ sung helper `is_denied_path(relative_path: &str) -> bool` (chặn `.git/`, `.env*`, `*.key`, `*.pem`, ...).
   - Bổ sung helper chuẩn hóa relative path dùng chung (hoặc tách từ `code_read::normalize_path`).
3. **`src/modules/files/service.rs`**:
   - Expose method `resolve_project_root(&self, project_id: u64) -> Result<PathBuf, FileServiceError>` và `resolve_search_scope(&self, project_id: u64, relative_path: Option<&str>) -> Result<(PathBuf, PathBuf), FileServiceError>` để `code_grep` không tự đọc DB trực tiếp.
4. **`src/modules/tools/edit_overlay.rs`** (mới):
   - Định nghĩa `StagedEntry`, `OverlaySnapshot`, `EditOverlaySource`, `NoopEditOverlay`.
   - Là điểm cắm duy nhất khi triển khai `EditCache` ở phase sau.
5. **`src/modules/tools/code_grep.rs`** (mới):
   - `GrepRequest`, `GrepResponse`, `GrepMatch`, `GrepFileSummary`, `GrepSource` (`Disk` | `EditOverlay`), `CodeGrepError`.
   - `grep(file_service, overlay, request)` chạy trên `spawn_blocking`.
   - Custom `grep_searcher::Sink` thu thập match, context lines, cắt `max_columns`, dừng sớm theo `max_per_file` và `limit`.
   - Bước enrich `symbol_key` tùy chọn từ `code_index_symbols` (batch 1 query cho các file `source == Disk` có match, tránh N+1 query).
6. **`src/modules/tools/mod.rs`**: export `pub mod code_grep;` và `pub mod edit_overlay;`.
7. **`src/modules/mcp/server.rs`**:
   - Thêm descriptor `"code_grep"` trong `tool(name: &str)`.
   - Đăng ký `"code_grep"` trong bộ tool của bound stdio session (cùng `code_search`, `code_read`).
   - Mở rộng `valid_arguments` nếu dùng `array` cho `glob`.
   - Thêm dispatch nhánh `"code_grep"` + mapping lỗi `code_grep_error(...)` (giống `code_search_error` / `code_read_error`).
   - Giữ `edit_overlay: Arc<dyn EditOverlaySource>` trong `Session` (mặc định `NoopEditOverlay`).
8. **`CLAUDE.md`**: cập nhật hướng dẫn workflow cho agent:
   - `code_search` cho tìm symbol/ngữ nghĩa/graph.
   - `code_grep` cho tìm exact literal/regex/config/file mới sửa hoặc staged.
   - `code_read` cho đọc thân symbol.

---

## 6. Lộ trình triển khai theo từng Phase

Mỗi phase là một mốc độc lập, biên dịch sạch và có test pass rõ ràng trước khi chuyển sang phase tiếp theo.

### Phase 1 — Security Boundary, `EditOverlaySource` & Core Engine
**Mục tiêu:** Dựng nền tảng sandbox, abstraction cho Edit Session, và lõi grep chạy được với bộ option cốt lõi.
- Thêm `ignore`, `grep-regex`, `grep-searcher` vào `Cargo.toml`.
- Bổ sung `is_denied_path` trong `src/modules/files/path_policy.rs` (chặn `.git/`, `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `id_rsa`, `id_ed25519`).
- Bổ sung `resolve_search_scope` (và `resolve_project_root`) trong `src/modules/files/service.rs`.
- Tạo `src/modules/tools/edit_overlay.rs` với `StagedEntry`, `OverlaySnapshot`, `EditOverlaySource`, `NoopEditOverlay`.
- Tạo `src/modules/tools/code_grep.rs` và export trong `src/modules/tools/mod.rs`:
  - Luồng đọc `EditOverlay > Disk` (không chạm `CodeCache`), binary skip, cắt `max_columns`, timeout `5s` trên `spawn_blocking`.
  - Hỗ trợ nhóm mode cốt lõi: `matches`, `files_with_matches`, `files`.
  - Hỗ trợ nhóm option cốt lõi: `pattern`, `fixed_strings`, `case_mode`, `word`, `path`, `glob`, `context_lines`, `limit`, `max_per_file`, `max_columns`, `include_overlay`.
- Unit test Phase 1:
  - Fixed strings, regex, smart/sensitive/insensitive case, word boundary, context lines, `files_with_matches`, `files`.
  - Chặn path traversal (`../`), absolute path, symlink thoát root, và security denylist (`.env`, `.git/`, `*.key`).
  - Binary skip, cắt dòng minified dài, dừng sớm theo `limit` và `max_per_file`.
  - Mock `EditOverlaySource`: `Modified` ghi đè đĩa, `Created` xuất hiện dù chưa có trên đĩa, `Deleted` bị ẩn, `include_overlay: false` chỉ quét đĩa.

### Phase 2 — Full `rg` Parity (Toàn bộ Modes & Options còn lại)
**Mục tiêu:** Đạt đủ bộ tính năng tương đương `rg` trên engine đã có mà không làm vỡ contract Phase 1.
- Bổ sung các `mode` còn lại: `files_without_match`, `count`, `count_matches`.
- Bổ sung toàn bộ nhóm option còn lại:
  - Pattern: `patterns` (`-e`), `line_regexp` (`-x`), `invert_match` (`-v`), `only_matching` (`-o`), `multiline` (`-U`), `multiline_dotall`, `crlf`.
  - File filtering: `paths`, `iglob`, `file_type` (`-t`), `type_not` (`-T`), `max_depth`, `max_filesize`, `include_hidden`, `respect_gitignore`.
  - Context: `before_context` (`-B`), `after_context` (`-A`).
  - Sắp xếp & thống kê: `sort` (`path` | `modified` | `none`), `sort_desc`, `stats`.
- Đảm bảo `include_hidden: true` và `respect_gitignore: false` **không bao giờ** bypass security denylist.
- Đảm bảo `EditOverlay` (`Created` / `Modified` / `Deleted`) tương thích nhất quán với mọi `mode` mới (`files_without_match`, `count`, `count_matches`, `files`) và mọi bộ lọc (`paths`, `glob`/`iglob`, `file_type`/`type_not`, `max_depth`, `max_filesize`, `sort`).
- Unit test Phase 2 phủ toàn bộ mode và option mới + validation lỗi (`invalid_request`, `invalid_pattern`, `invalid_glob`, `invalid_file_type`).

### Phase 3 — Tích hợp MCP Server, Symbol Handoff & Integration Tests
**Mục tiêu:** Expose `code_grep` qua MCP stdio dưới sự giám sát đầy đủ của ForgeRust và kiểm chứng end-to-end.
- Mở rộng `valid_arguments` trong `src/modules/mcp/server.rs` hỗ trợ `Value::Array` (`minItems`, `maxItems`, `items`) và union type `["array", "null"]` / `["integer", "null"]`.
- Thêm descriptor `"code_grep"` trong `tool(name: &str)` và đăng ký vào `ToolRegistry` + bound stdio `Session` (khóa unbound HTTP/stdio, cấm `project_id` trong args).
- Thêm `edit_overlay: Arc<dyn EditOverlaySource>` vào `Session` (mặc định `NoopEditOverlay`) và mapping lỗi `code_grep_error(...)`.
- Bổ sung `include_symbols` (batch 1 query trên `code_index_symbols` cho các match `source == "disk"` khi số match `<= 50`) để gắn `symbol_key` handoff thẳng sang `code_read`.
- Ghi audit/telemetry structured log bằng `tracing`.
- Viết integration test trong `tests/code_grep.rs` và bổ sung test vào `tests/mcp_stdio.rs` (handoff `code_grep -> code_read`, unbound rejection, `CodeCache` không bị chạm khi gọi `code_grep`).
- Cập nhật `CLAUDE.md` bổ sung hướng dẫn dùng `code_grep` song song với `code_search` và `code_read`.

### Phase 4 — Tích hợp `EditCache` / Edit Session (Tương lai)
Khi triển khai `docs/edit-section-cache/mota.md`:
- Implement `EditOverlaySource` cho `EditCache` với key `(project_id, workspace_id, normalized_relative_path)`.
- Gắn `workspace_id` vào `Session` khi gọi `begin_edit_session`.
- `code_grep` tự động nhìn thấy file `Modified` / `Created` và ẩn file `Deleted` trong workspace đó mà **không chạm vào `CodeCache` và không làm bẩn `code_search` index**.
- Sau `commit`: `FileService` ghi atomic ra đĩa -> invalidate `CodeCache` -> xóa overlay -> `code_grep` quay lại đọc bản đĩa mới ngay lập tức (không phải đợi worker index xong).

---

## 7. Tiêu chí nghiệm thu (Acceptance Criteria)

1. `code_grep` chạy được qua MCP stdio trên bound project, không cần binary `rg` cài sẵn trên hệ thống.
2. Không bao giờ ghi hoặc evict entry trong `CodeCache` khi chạy `code_grep`.
3. Mọi attempt vượt `root_path` (path traversal, absolute path, symlink ngoài root) hoặc đọc file trong denylist (`.env`, `*.key`, `.git/`) đều bị chặn và có test kiểm chứng.
4. Test giả lập `EditOverlaySource` chứng minh đầy đủ 3 trạng thái `Modified`, `Created`, `Deleted` đều phản ánh tức thì qua `code_grep` với đúng cờ `source: "edit_overlay"`, `dirty: true`.
5. `cargo test` toàn bộ suite hiện có + suite test mới của `code_grep` pass hoàn toàn, không ảnh hưởng contract của `code_search` và `code_read`.
