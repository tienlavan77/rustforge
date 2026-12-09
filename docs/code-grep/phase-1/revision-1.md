# `code_grep` Phase 1 — Security Boundary, `EditOverlaySource` và Core Engine

> Ngày: 2026-12-08  
> Revision: 1  
> Trạng thái: **PHASE 1 ACCEPTED — core, production integration và full repository acceptance COMPLETED; xem [report.md](report.md)**  
> Tài liệu gốc: `docs/code-grep/plan.md`, `docs/edit-section-cache/mota.md`  
> Phạm vi: xây dựng lớp security boundary (`is_denied_path`, `resolve_search_scope`), abstraction `EditOverlaySource`, và shared domain `modules::tools::code_grep` cho tập mode/option cốt lõi; chưa triển khai full `rg` parity (Phase 2), MCP server registration & symbol handoff (Phase 3), hoặc `EditCache` thật (Phase 4).

---

## 1. Mục tiêu Phase 1

Dựng nền tảng shared domain `code_grep` có khả năng quét nhanh bằng engine lõi của ripgrep (`ignore` + `grep-regex` + `grep-searcher`) nhưng nằm hoàn toàn trong ranh giới giám sát của ForgeRust:

```text
Caller / Adapter (sau này: MCP stdio Session / CLI)
  -> GrepRequest (project_id bound từ trusted context)
  -> modules::tools::code_grep::grep()
       ├── Validate request + compile matcher (grep-regex)
       ├── Resolve project root & search scope qua FileService / path_policy
       ├── Snapshot EditOverlaySource (Phase 1: NoopEditOverlay; test: MockEditOverlay)
       └── Quét Virtual View: EditOverlay > Disk (KHÔNG ghi vào CodeCache)
  -> GrepResponse
```

Các mục tiêu bắt buộc đạt được ngay trong Phase 1:
1. **Project isolation & Security denylist cứng** qua `FileService` và `path_policy`.
2. **Không chạm vào `CodeCache`**: mọi thao tác quét đọc đĩa trực tiếp qua OS page cache (và đọc RAM từ `OverlaySnapshot` đối với file dirty), tuyệt đối không ghi hoặc evict `CodeCache`.
3. **Sẵn sàng cho Edit Session**: thiết kế `EditOverlaySource` và `OverlaySnapshot` sạch, kiểm chứng đầy đủ 3 trạng thái `Modified` / `Created` / `Deleted` bằng mock overlay test.
4. **Core engine deterministic, bounded và non-blocking**: chạy trên `tokio::task::spawn_blocking`, có timeout cứng `5s`, bỏ qua binary, cắt dòng minified dài (`max_columns`), dừng sớm theo `limit` / `max_per_file`.

---

## 2. Bối cảnh production hiện tại

Các boundary đang hoạt động cần giữ nguyên và tái sử dụng:
- `src/modules/files/path_policy.rs`: đã có `resolve(root, relative_path)` chặn empty/control/null, absolute path, `..`, và symlink thoát khỏi `root`.
- `src/modules/files/error.rs`: đã có sẵn `FileServiceError::ProtectedPath(String)`, `AbsolutePathNotAllowed`, `PathTraversalNotAllowed`, `SymlinkOutsideProjectRoot`, `ProjectNotFound`, `ProjectRootMissing`.
- `src/modules/files/service.rs`: là boundary duy nhất tra cứu `root_path` của project từ DB (`FileService::root(project_id)`).
- `src/modules/tools/code_read.rs`: sở hữu `CodeCache` (500 MiB LRU) dùng cho `code_read` — **không sửa** trong Phase 1.
- `src/modules/tools/code_search.rs`: tìm kiếm trên snapshot index đã commit — **không sửa** trong Phase 1.
- `src/modules/mcp/server.rs`: MCP adapter — **chưa sửa** trong Phase 1 (thuộc Phase 3).

---

## 3. Phạm vi thay đổi

### 3.1. Trong phạm vi Phase 1
1. **`Cargo.toml`**: thêm 3 crate lõi của ripgrep:
   - `ignore = "0.4"`
   - `grep-regex = "0.1"`
   - `grep-searcher = "0.1"`
2. **`src/modules/files/path_policy.rs`**:
   - Bổ sung `normalize_relative_path(relative_path: &str) -> Result<String, FileServiceError>` (chuẩn hóa phân tách `/`, bỏ `./` đầu, chặn empty/null/control/absolute/`..`).
   - Bổ sung `is_denied_path(relative_path: &str) -> bool` chặn các đường dẫn nhạy cảm / VCS:
     - Thư mục/segment: `.git`
     - Tên file: `.env`, `.env.*`, `id_rsa`, `id_ed25519`, `id_ecdsa`, `id_dsa`
     - Đuôi file: `.pem`, `.key`, `.p12`, `.pfx`, `.jks`
3. **`src/modules/files/service.rs`**:
   - Bổ sung `resolve_search_scope(&self, project_id: u64, relative_path: Option<&str>) -> Result<SearchScope, FileServiceError>` trả về `project_root` đã canonicalize, `target_path` đã canonicalize nằm trong `project_root`, và `normalized_prefix: Option<String>`.
   - Nếu `relative_path` trỏ vào đường dẫn bị `path_policy::is_denied_path` chặn -> trả `Err(FileServiceError::ProtectedPath(...))`.
4. **`src/modules/tools/edit_overlay.rs`** (mới):
   - Định nghĩa `StagedEntry`, `OverlaySnapshot`, `EditOverlaySource`, `NoopEditOverlay`.
5. **`src/modules/tools/code_grep.rs`** (mới):
   - Định nghĩa `GrepMode` (Phase 1: `Matches`, `FilesWithMatches`, `Files`), `CaseMode` (`Smart`, `Sensitive`, `Insensitive`), `GrepSource` (`Disk`, `EditOverlay`), `GrepRequest`, `GrepResponse`, `GrepMatch`, `GrepFileSummary`, `CodeGrepError`.
   - Hàm domain chính:
     - `pub async fn grep(file_service: &FileService, overlay: &dyn EditOverlaySource, request: GrepRequest) -> Result<GrepResponse, CodeGrepError>`
     - Hàm nội bộ thuần filesystem `grep_in_root(scope: SearchScope, overlay: OverlaySnapshot, request: GrepRequest)` để unit test không cần MySQL vẫn chạy độc lập, nhanh và deterministic.
   - Luồng quét:
     - Build `RegexMatcher` từ `grep-regex` (`fixed_strings`, `case_mode`, `word`, `size_limit = 10 MiB`, `dfa_size_limit = 10 MiB`).
     - Build `Override` từ `glob` (nếu có) qua `ignore::overrides::OverrideBuilder`.
     - Build `Searcher` từ `grep-searcher` (`binary_detection(BinaryDetection::quit(b'\x00'))`, `line_number(true)`, `before_context` / `after_context` theo `context_lines`).
     - Duyệt đĩa qua `ignore::WalkBuilder::new(&scope.target_path)` với `follow_links(false)`, `standard_filters(true)` (tôn trọng `.gitignore`, ẩn hidden mặc định), bỏ qua file > `2 MiB` và mọi path bị `is_denied_path`.
     - Với từng file đĩa:
       - Nếu thuộc `overlay.entries` với `StagedEntry::Deleted` -> bỏ qua.
       - Nếu thuộc `overlay.entries` với `StagedEntry::Modified { content, .. }` -> quét từ `&content` bằng `searcher.search_slice(...)`, gắn `source = EditOverlay, dirty = true`, đánh dấu đã xử lý.
       - Ngược lại -> quét từ đĩa bằng `searcher.search_path(...)`, gắn `source = Disk, dirty = false`.
     - Duyệt phần còn lại của `overlay.entries` là `StagedEntry::Created { content, .. }`:
       - Kiểm tra `is_denied_path`, khớp `scope.normalized_prefix`, khớp `glob` override (nếu có), kiểm tra `content.len() <= max_filesize`.
       - Quét bằng `searcher.search_slice(...)` (hoặc liệt kê nếu `mode == Files`), gắn `source = EditOverlay, dirty = true`.
     - Cắt dòng dài quá `max_columns` quanh vị trí match kèm `…` và gắn `line_truncated: true`.
     - Sort kết quả deterministic theo `(path ASC, line ASC, column ASC)` và áp dụng `limit` + `truncated`.
     - Chạy toàn bộ trong `tokio::task::spawn_blocking` bọc bởi `tokio::time::timeout(Duration::from_secs(5), ...)` kèm `Arc<AtomicBool>` cancel flag để luồng blocking dừng sớm khi hết giờ hoặc chạm trần.
6. **`src/modules/tools/mod.rs`**: export `pub mod code_grep;` và `pub mod edit_overlay;`.
7. **Unit tests**: đặt trong `src/modules/files/path_policy.rs` và `src/modules/tools/code_grep.rs` (dùng thư mục tạm `std::env::temp_dir()`).

### 3.2. Ngoài phạm vi Phase 1
- Các mode Phase 2: `files_without_match`, `count`, `count_matches`.
- Các option Phase 2: `patterns`, `line_regexp`, `invert_match`, `only_matching`, `multiline`, `multiline_dotall`, `crlf`, `paths`, `iglob`, `file_type`, `type_not`, `max_depth`, `max_filesize` override, `include_hidden`, `respect_gitignore`, `before_context`/`after_context` tách riêng, `sort`/`sort_desc`, `stats`.
- Đăng ký MCP tool `"code_grep"`, `valid_arguments` mở rộng, `ToolRegistry`, `Session` wiring, và `include_symbols` DB enrich (thuộc Phase 3).
- Integration tests qua MySQL/MCP stdio (`tests/code_grep.rs`, `tests/mcp_stdio.rs` — thuộc Phase 3).
- `EditCache` / `EditWorkspace` production implementation (thuộc Phase 4).
- Không chỉnh sửa `CodeCache` hay `code_read.rs` / `code_search.rs`.

---

## 4. Contract đề xuất (Phase 1)

### 4.1. `src/modules/tools/edit_overlay.rs`

```rust
use std::{collections::HashMap, sync::Arc};

/// One staged file entry inside an active edit workspace.
/// Một file staged trong edit workspace đang hoạt động.
#[derive(Debug, Clone)]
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

/// Lock-free snapshot of dirty files for one grep execution.
/// Snapshot không cần lock của các file dirty cho một lần chạy grep.
#[derive(Debug, Clone, Default)]
pub struct OverlaySnapshot {
    pub workspace_id: Option<String>,
    pub entries: HashMap<String, StagedEntry>, // key = normalized project-relative path
}

/// Read-only boundary between tools (code_grep/code_read) and future EditCache.
/// Boundary chỉ đọc giữa các tool và EditCache trong tương lai.
pub trait EditOverlaySource: Send + Sync {
    fn snapshot(&self, project_id: u64, workspace_id: Option<&str>) -> OverlaySnapshot;
}

/// Default empty overlay used before Edit Session is implemented.
/// Overlay rỗng mặc định dùng trước khi Edit Session được triển khai.
#[derive(Debug, Default)]
pub struct NoopEditOverlay;

impl EditOverlaySource for NoopEditOverlay {
    fn snapshot(&self, _project_id: u64, _workspace_id: Option<&str>) -> OverlaySnapshot {
        OverlaySnapshot::default()
    }
}
```

### 4.2. `src/modules/tools/code_grep.rs` — Request / Response / Error

```rust
pub const DEFAULT_LIMIT: usize = 50;
pub const MAX_LIMIT: usize = 500;
pub const DEFAULT_MAX_PER_FILE: usize = 10;
pub const MAX_PER_FILE: usize = 100;
pub const DEFAULT_MAX_COLUMNS: usize = 240;
pub const MIN_MAX_COLUMNS: usize = 40;
pub const MAX_MAX_COLUMNS: usize = 2000;
pub const DEFAULT_MAX_FILESIZE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GrepMode {
    #[default]
    Matches,
    FilesWithMatches,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    #[default]
    Smart,
    Sensitive,
    Insensitive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrepSource {
    Disk,
    EditOverlay,
}

#[derive(Debug, Clone)]
pub struct GrepRequest {
    pub project_id: u64,                 // server/session-bound
    pub workspace_id: Option<String>,    // server/session-bound
    pub mode: GrepMode,
    pub pattern: Option<String>,         // required when mode != Files
    pub fixed_strings: bool,
    pub case_mode: CaseMode,
    pub word: bool,
    pub path: Option<String>,            // project-relative file or dir
    pub glob: Vec<String>,               // max 16 patterns
    pub context_lines: usize,            // 0..=10 (Phase 1 default 0)
    pub limit: usize,                    // 1..=500 (default 50)
    pub max_per_file: usize,             // 1..=100 (default 10)
    pub max_columns: usize,              // 40..=2000 (default 240)
    pub include_overlay: bool,           // default true
}
```

Response:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepMatch {
    pub path: String,
    pub line: u64,                       // 1-based
    pub column: usize,                   // 1-based byte/char column of first match
    pub text: String,
    pub line_truncated: bool,
    pub context_before: Vec<String>,
    pub context_after: Vec<String>,
    pub source: GrepSource,
    pub dirty: bool,
    pub symbol_key: Option<String>,      // Phase 1: always None; populated in Phase 3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepFileSummary {
    pub path: String,
    pub source: GrepSource,
    pub dirty: bool,
    pub match_count: Option<usize>,      // None for Files / FilesWithMatches
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrepResponse {
    pub project_id: u64,
    pub workspace_id: Option<String>,
    pub mode: GrepMode,
    pub pattern: Option<String>,
    pub truncated: bool,
    pub files_scanned: usize,
    pub files_matched: usize,
    pub total_matches: usize,
    pub matches: Vec<GrepMatch>,
    pub files: Vec<GrepFileSummary>,
}
```

Error contract (`CodeGrepError`):

```rust
#[derive(Debug)]
pub enum CodeGrepError {
    InvalidRequest(String),
    InvalidPattern(String),
    InvalidGlob(String),
    InvalidPath(String),
    DeniedPath(String),
    Timeout,
    FileService(FileServiceError),
    Internal(String),
}
```

Mapping từ `FileServiceError`:
- `AbsolutePathNotAllowed` / `PathTraversalNotAllowed` / `SymlinkOutsideProjectRoot` / `InvalidRelativePath` -> `CodeGrepError::InvalidPath`
- `ProtectedPath(p)` -> `CodeGrepError::DeniedPath(p)`
- Các lỗi khác (`ProjectNotFound`, `ProjectRootMissing`, `FileNotFound`, `Database`, `Filesystem`) -> `CodeGrepError::FileService`

---

## 5. Chi tiết xử lý edge cases trong Phase 1

1. **`path` là 1 file đơn lẻ vs 1 thư mục:**
   - Nếu `target_path` là file đơn lẻ trên đĩa: vẫn kiểm tra `is_denied_path`, `Deleted` overlay, `Modified` overlay.
   - Nếu `path` chưa tồn tại trên đĩa nhưng **tồn tại trong `overlay.entries` dưới dạng `StagedEntry::Created`**: khi `include_overlay == true`, vẫn cho phép grep file `Created` đó (sau khi đã qua `normalize_relative_path` và `is_denied_path`).
2. **Symlink bên trong thư mục quét:**
   - `WalkBuilder::follow_links(false)` bỏ qua symlink khi walk.
   - Nếu caller truyền trực tiếp `path` là symlink trỏ ra ngoài root -> `path_policy::resolve` trả `SymlinkOutsideProjectRoot` -> `CodeGrepError::InvalidPath`.
3. **File binary (kể cả trong `EditOverlay`):**
   - `BinaryDetection::quit(b'\x00')` áp dụng đồng nhất cho cả `search_path` (đĩa) và `search_slice` (overlay).
4. **Cắt dòng dài (`max_columns`) an toàn UTF-8:**
   - Tuyệt đối không cắt giữa chuỗi UTF-8 multi-byte (dùng `.chars()` / char boundary).
   - Nếu dòng khớp vượt `max_columns`, giữ cửa sổ quanh vị trí match (`column`) và thêm `…` hai đầu nếu bị cắt; đặt `line_truncated = true`.
   - Các dòng `context_before` / `context_after` cũng cắt theo `max_columns` để tránh context line minified làm nổ output.
5. **Thứ tự & `truncated`:**
   - Khi chạm `limit` trong lúc quét, dừng sớm qua `cancel` flag và đặt `truncated = true`.
   - Sau khi kết thúc quét, luôn sort kết quả theo `(path ASC, line ASC, column ASC)` (với `Matches`) hoặc `(path ASC)` (với `FilesWithMatches` / `Files`).
6. **Không bao giờ chạm `CodeCache`:**
   - `code_grep::grep()` không nhận tham số `CodeCache` trong signature — đảm bảo ở mức biên dịch (compile-time guarantee) rằng `code_grep` không thể ghi hay evict `CodeCache`.

---

## 6. Kế hoạch kiểm thử (Test Matrix Phase 1)

### 6.1. Unit tests trong `src/modules/files/path_policy.rs`
- `is_denied_path` chặn `.git/config`, `.git/HEAD`, `sub/.git/index`, `.env`, `.env.local`, `config/.env.production`, `certs/server.pem`, `secrets/app.key`, `keys/id_rsa`, `keys/id_ed25519`.
- `is_denied_path` cho phép `src/main.rs`, `docs/env-guide.md`, `src/key_store.rs`, `.github/workflows/ci.yml`.
- `normalize_relative_path` chuẩn hóa `./src/lib.rs` -> `src/lib.rs`, từ chối `/etc/passwd`, `../outside`, `a\0b`.

### 6.2. Unit tests trong `src/modules/tools/code_grep.rs`
1. **Pattern matching cơ bản:**
   - Regex match kèm đúng `line` (1-based), `column`, `text`.
   - `fixed_strings: true` khớp chính xác ký tự đặc biệt `foo.bar(baz[0])`.
   - `case_mode`: `Smart` (lowercase ignore case, uppercase case-sensitive), `Sensitive`, `Insensitive`.
   - `word: true` khớp `id` độc lập, bỏ qua `project_id` và `valid`.
   - `context_lines: 2` trả đúng `context_before` / `context_after`.
2. **Modes Phase 1:**
   - `GrepMode::FilesWithMatches` trả đúng danh sách file khớp, `matches` rỗng.
   - `GrepMode::Files` liệt kê file hợp lệ (tôn trọng `.gitignore`, `glob`, `path`, `EditOverlay`), từ chối nếu truyền kèm `pattern`.
3. **Security & Bounds:**
   - Chặn `path` là `../outside`, `/etc/passwd`, symlink ra ngoài root -> `CodeGrepError::InvalidPath`.
   - Chặn `path` là `.env`, `.git/config`, `secret.key` -> `CodeGrepError::DeniedPath`.
   - Quét cả project root tự động bỏ qua `.env`, `.env.local`, `.git/`, `private.pem`, file binary có `\0`.
   - Dòng minified dài hơn `max_columns` bị cắt gọn UTF-8 an toàn kèm `line_truncated: true`.
   - `max_per_file` và `limit` giới hạn đúng và đặt `truncated: true`.
   - `glob` include/exclude (`["*.rs", "!ignored/**"]`) hoạt động đúng và **không** mở khóa `.env` dù truyền `glob: [".env"]`.
   - Regex không hợp lệ trả `CodeGrepError::InvalidPattern`; glob không hợp lệ trả `CodeGrepError::InvalidGlob`.
4. **EditOverlay (Mock `EditOverlaySource`):**
   - `StagedEntry::Modified`: thấy nội dung mới trong overlay (`source: EditOverlay, dirty: true`), không thấy nội dung cũ trên đĩa.
   - `StagedEntry::Created`: thấy file mới chưa tồn tại trên đĩa (cả `Matches`, `FilesWithMatches`, `Files`, và khi `path` trỏ thẳng tới file `Created`).
   - `StagedEntry::Deleted`: ẩn hoàn toàn file đã tồn tại trên đĩa khỏi cả `Matches`, `FilesWithMatches`, và `Files`.
   - `include_overlay: false`: bỏ qua toàn bộ overlay, trả về đúng trạng thái đĩa gốc.

---

## 7. Tiêu chí hoàn thành Phase 1 (Definition of Done)

1. `cargo check` và `cargo test` pass toàn bộ suite cũ + toàn bộ unit tests mới của `path_policy` và `code_grep`.
2. Không có warning mới từ `cargo clippy` / `cargo test` trên các file vừa thêm/sửa.
3. `code_grep` không phụ thuộc `CodeCache` và không sửa contract của `code_search`, `code_read`, hay MCP server hiện tại.
4. Sẵn sàng chuyển thẳng sang **Phase 2 (Full `rg` Parity)** mà không cần phá vỡ struct/trait đã dựng ở Phase 1.
