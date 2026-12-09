# `code_grep` Phase 1 — Revision 2

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-grep/phase-1/report.md`, `docs/code-grep/phase-1/revision-1.md`  
> Trạng thái: **CORE IMPLEMENTED — cần sửa edge-case/hiệu năng/contract còn thiếu và hoàn tất acceptance gate cho Phase 1**

---

## 1. Tóm tắt đánh giá từ `report.md` và code hiện tại

Phase 1 Revision 1 đã dựng xong nền tảng sạch:
- Engine in-process (`ignore`, `grep-regex`, `grep-searcher`, `grep-matcher`), không gọi subprocess `rg`, không phụ thuộc `CodeCache`.
- FileService làm boundary duy nhất mở/đọc file (`search_scope_at`, `search_resolve`, `search_walk`, `read_search_file` kèm `O_NOFOLLOW` + kiểm tra `/proc/self/fd`), denylist cứng, ignore rules đọc qua FileService.
- `EditOverlaySource` / `OverlaySnapshot` / `StagedEntry` / `NoopEditOverlay` hoạt động đủ 3 trạng thái `Modified` / `Created` / `Deleted`.
- 16 unit tests `code_grep` + 2 unit tests `path_policy` + 103 lib tests PASS; không có clippy warning trong các file mới.

Tuy nhiên, vẫn còn **5 điểm cần xử lý triệt để trước khi đóng Phase 1** (gồm 4 điểm trong code/test và 1 điểm acceptance gate):

1. **Bug/sai lệch cờ `truncated` khi chạm `cap` đúng bằng dòng khớp cuối cùng** (`src/modules/tools/code_grep.rs:448`).
2. **Hiệu năng traversal & đánh giá `.gitignore`/`.ignore`**: hiện tại `search_candidate_allowed` (`src/modules/files/search.rs:201-279`) đọc lại `.gitignore`/`.ignore` từ đĩa và build `GitignoreBuilder` lại **cho từng entry một**, gây O(files × depth) lần mở/đọc file và parse ignore.
3. **Edge-case `GrepMode::Files` + `max_per_file` / `truncated` và `path` trỏ file bị `Deleted` trong overlay**:
   - Khi `scope.target_path` trỏ vào file đĩa đang tồn tại nhưng bị `StagedEntry::Deleted` trong overlay -> hiện tại `target_exists == true` nên trả 0 kết quả hợp lệ, cần test rõ contract này.
   - Khi `request.path` là file đơn lẻ bị hidden hoặc khớp `.gitignore` (ví dụ `path = ".github/workflows/ci.yml"` hoặc file ignored được truyền tường minh) -> cần test rõ contract khớp `rg` (explicit path override hidden/ignore nhưng vẫn tuyệt đối chặn `is_denied_path`).
   - Khi `files.len() == request.limit` ở entry cuối cùng của toàn bộ tập file -> hiện tại dòng 458-460 đặt `response.truncated = true` ngay cả khi **không còn file/match nào phía sau** (false positive `truncated`).
4. **Thiếu DB-backed integration test cho `code_grep::grep(&file_service, ...)`** qua đường production thật (`FileService::resolve_search_scope(project_id, ...)`): toàn bộ 16 test hiện tại chạy qua `grep_in_root` với `SearchFixture`, chưa kiểm chứng end-to-end đường `project_id -> DB -> FileService::root(project_id) -> resolve_search_scope -> grep` (kể cả cách ly giữa 2 `project_id` khác nhau, `ProjectNotFound`, và `ProjectRootMissing`).
5. **Acceptance toàn repo đang PARTIAL** do `mcp_http_limits::http_in_flight_limit_and_close` gặp MariaDB error `1044` (`LOCK TABLES skills WRITE` trên `forgerust_mcp_test_%`).

Revision 2 này **chỉ hoàn tất Phase 1**. Không mở Phase 2 (`files_without_match`, `count`, `multiline`, …) và không sửa MCP server (Phase 3).

---

## 2. Hướng dẫn code chi tiết

### 2.1. Sửa false-positive `truncated` khi vừa chạm đúng giới hạn (`limit` / `max_per_file`)

**Vấn đề hiện tại trong `src/modules/tools/code_grep.rs`:**
- Ở `scan_file` (dòng 419-450): truyền `cap = remaining.min(request.max_per_file)` và đặt `response.truncated |= found.len() == cap;`. Nếu 1 file có **đúng** `max_per_file` dòng khớp (ví dụ `max_per_file = 2` và file chỉ có đúng 2 dòng khớp), `found.len() == cap` bật `truncated = true` sai thực tế.
- Ở vòng lặp `for path in paths` (dòng 453-461): khi `count >= request.limit`, bật `response.truncated = true; break;` ngay cả khi `path` đó là phần tử cuối cùng và không còn ứng viên hợp lệ nào phía sau.

**Cách sửa:**
1. Trong `scan_file`: thay vì dừng ở `matches.len() == cap`, hãy cho `sinks::Bytes` kiểm tra thêm **1 match kế tiếp** (`cap + 1` probe):
   - Khi `matches.len() < cap`: push `GrepMatch` bình thường và trả `Ok(true)`.
   - Khi `matches.len() == cap`: nếu sink nhận thêm 1 dòng khớp nữa, đánh dấu `file_truncated = true` và trả `Ok(false)` để dừng ngay (không cấp phát thêm `GrepMatch`, không build context).
   - Trả về `(Vec<GrepMatch>, bool /* has_more */)` từ `scan_file`.
   - Trong `grep_in_root`: chỉ set `response.truncated |= has_more`.
2. Ở mức `limit` toàn cục (cho cả `Matches`, `FilesWithMatches`, `Files`):
   - Khi đã đủ `request.limit`:
     - Với `Matches`: nếu `scan_file` vừa trả `has_more == true` thì `response.truncated = true; break;`. Nếu `has_more == false`, tiếp tục kiểm tra xem còn file sau có thêm ít nhất 1 match nữa không — hoặc đơn giản hơn: trong vòng lặp, nếu `count >= request.limit`, chỉ set `response.truncated = true; break;` khi phát hiện được thêm **1 item hợp lệ nữa** (1 file hợp lệ ở `Files`, 1 file khớp ở `FilesWithMatches`, hoặc 1 dòng khớp ở `Matches`).
     - Để tránh đọc thừa nhiều file khi đã đủ `limit`, dùng probe `cap = 1` ở chế độ "check-has-more": ngay khi tìm thấy 1 item vượt trần -> `response.truncated = true; break;`. Nếu quét hết không còn item nào -> `response.truncated` giữ nguyên `false`.
3. Cập nhật unit test xác nhận cả 2 chiều:
   - Có đúng `limit` kết quả và không còn kết quả sau -> `truncated == false`.
   - Có `limit + 1` kết quả -> trả đúng `limit` kết quả và `truncated == true`.
   - Có đúng `max_per_file` match trong 1 file -> `truncated == false`.
   - Có `max_per_file + 1` match trong 1 file -> trả `max_per_file` match và `truncated == true`.

---

### 2.2. Cache rule `.gitignore` / `.ignore` theo thư mục trong một lần grep

**Vấn đề hiện tại trong `src/modules/files/search.rs`:**
- `search_candidate_allowed` (dòng 243-277) lặp qua mọi thư mục cha từ `project_root` tới `parent`, mỗi lần gọi `FileService::read_search_file(..., ".gitignore" | ".ignore", 64 * 1024)` và `GitignoreBuilder::build()` lại từ đầu cho **mỗi file/thư mục** trong cây.
- Với repo vài nghìn file, điều này gây hàng chục nghìn syscall `open`/`read`/`readlink("/proc/self/fd/...")` và compile glob lặp lại, dễ chạm timeout 5s ở repo thật.

**Cách sửa:**
1. Tạo struct nội bộ `SearchIgnoreCache` (chỉ sống trong phạm vi 1 lần chạy `grep_in_root`, không lưu global hay chạm `CodeCache`):
   ```rust
   pub(crate) struct SearchIgnoreCache {
       // key = canonical directory PathBuf inside scope.project_root
       // value = compiled Option<ignore::gitignore::Gitignore> (None nếu thư mục không có .gitignore/.ignore)
       dirs: HashMap<PathBuf, Option<ignore::gitignore::Gitignore>>,
   }
   ```
2. Đưa `Arc<Mutex<SearchIgnoreCache>>` (hoặc `&mut SearchIgnoreCache` ở ngoài walker) vào `FileService::search_walk` và `FileService::search_overlay_allowed`:
   - Khi kiểm tra một `directory`: nếu `dirs.contains_key(&directory)` -> dùng lại `Gitignore` đã compile, không mở file lại.
   - Nếu chưa có trong cache -> đọc `.gitignore` và `.ignore` qua đúng `FileService::read_search_file(scope, relative_ignore, 64 * 1024)` (giữ nguyên 100% security boundary: no-follow, root confinement, size cap 64 KiB, fail-closed trên lỗi I/O hoặc UTF-8 lỗi) rồi lưu vào `dirs`.
3. Đảm bảo `SearchWalk` dùng `SearchIgnoreCache` trong closure `filter_entry` và tái sử dụng cùng cache đó khi kiểm tra `StagedEntry::Created` qua `search_overlay_allowed`.
4. Thêm unit test xác nhận hành vi ignore vẫn giữ nguyên với `.gitignore` lồng nhau (root + subdir + negation `!keep.log`) và symlink `.gitignore` trỏ ra ngoài root vẫn bị từ chối fail-closed.

---

### 2.3. Kiểm tra & bổ sung các edge cases còn thiếu trong `code_grep`

1. **`scan_file` không xây dựng `lines` cho toàn bộ file khi `context_lines == 0`:**
   - Hiện tại dòng 500-501 trong `src/modules/tools/code_grep.rs`:
     ```rust
     let text = String::from_utf8_lossy(content);
     let lines: Vec<&str> = text.lines().collect();
     ```
     luôn allocate và tách dòng cho cả file lên tới 2 MiB ngay cả khi `context_lines == 0` hoặc mode là `FilesWithMatches` (không hề dùng `context_before` / `context_after`).
   - **Sửa:** chỉ tạo `lines` (lazy hoặc khi `request.context_lines > 0 && request.mode == GrepMode::Matches`). Với `context_lines == 0` hoặc `FilesWithMatches`, truyền rỗng và không cấp phát `String`/`Vec<&str>` thừa.
2. **Bổ sung unit test cho các edge cases biên:**
   - `path` trỏ trực tiếp tới 1 file tồn tại trên đĩa nhưng bị đánh dấu `StagedEntry::Deleted` trong overlay -> trả 0 match / 0 file (không trả `FileNotFound` sai nếu target có tồn tại, hoặc xác định nhất quán và assert rõ). *Quy ước chuẩn Phase 1:* file bị `Deleted` trong virtual view coi như không còn match nào; khi `path` trỏ thẳng tới file `Deleted`, trả `Ok(GrepResponse)` rỗng (`files_scanned: 0, matches: [], files: []`) — đồng nhất với trạng thái đã có trong `grep_in_root` (`target_exists == true`).
   - `path` trỏ trực tiếp tới file hidden hợp lệ (ví dụ `.github/workflows/ci.yml`) -> khớp được (explicit path override hidden), nhưng `path = ".env"` hoặc `path = ".git/config"` vẫn bị chặn `CodeGrepError::DeniedPath`.
   - File trên đĩa bị `Modified` thành binary (chứa `\0`) hoặc vượt `DEFAULT_MAX_FILESIZE_BYTES` trong overlay -> bị bỏ qua ở `Matches`/`FilesWithMatches` (không leak nội dung cũ trên đĩa).
   - `path = "."` và `path = "./src"` hoạt động đúng và cho cùng kết quả chuẩn hóa.

---

### 2.4. Bổ sung DB-backed integration test cho production path `code_grep::grep`

Phase 1 hiện mới test `grep_in_root` (bỏ qua DB). Để khóa chặt contract production của `FileService::resolve_search_scope(project_id, ...)` trước khi sang Phase 2, bổ sung test target `tests/code_grep.rs` (dùng cùng pattern DB fixture disposable như `tests/code_read.rs` / `tests/file_service.rs`):

Tối thiểu phải kiểm chứng:
1. `code_grep::grep(&file_service, &NoopEditOverlay, request)` tìm đúng file trong project của `project_id` A.
2. Cách ly project: `project_id` B không thấy file của `project_id` A dù truyền cùng `path` và `pattern`.
3. `project_id` không tồn tại -> trả `CodeGrepError::FileService(FileServiceError::ProjectNotFound)`.
4. `project_id` có `root_path` không tồn tại trên đĩa -> trả `CodeGrepError::FileService(FileServiceError::ProjectRootMissing)`.
5. `path` trỏ secret (`.env`, `.git/config`) hoặc traversal (`../outside`) qua `code_grep::grep` -> trả đúng `CodeGrepError::DeniedPath` / `CodeGrepError::InvalidPath`.
6. Mock `EditOverlaySource` truyền vào `code_grep::grep` (production async entrypoint) phản ánh đúng `Modified` / `Created` / `Deleted` theo `(project_id, workspace_id)`.

> Lưu ý: tạo file fixture trong test thông qua `FileService::create_project_root` / `FileService::write_file` (hoặc helper boundary hiện có của `tests/code_read.rs` / `tests/file_service.rs`), không ghi ngoài thư mục tạm thuộc test sở hữu và luôn cleanup khi kết thúc.

---

### 2.5. Hoàn tất Acceptance Gate toàn repository (`mcp_http_limits`)

Theo `docs/code-grep/phase-1/report.md`, lỗi duy nhất còn lại trong full regression là `mcp_http_limits::http_in_flight_limit_and_close` fail do MariaDB error `1044` khi chạy `LOCK TABLES skills WRITE` trên schema disposable `forgerust_mcp_test_*`.

Quy trình xử lý:
1. **Không sửa test `mcp_http_limits.rs`, không bỏ/ignore test, không tự sửa quyền trên database ứng dụng.**
2. Sau khi user/DBA đã cấp quyền chỉ cho prefix schema test:
   ```sql
   GRANT LOCK TABLES ON `forgerust_mcp_test_%`.*
   TO 'forgerust'@'127.0.0.1';
   FLUSH PRIVILEGES;
   ```
3. Chạy lại toàn bộ suite trên **một schema disposable mới** (đảm bảo **không** truyền `FORGERUST_CONFIG_FILE` làm override `HOME` cho `worker_startup`, giữ nguyên bài học từ Revision 1):
   - `cargo fmt --check`
   - `cargo clippy --lib --tests` (không có warning mới ở các file `code_grep`, `edit_overlay`, `search`, `path_policy`, `tests/code_grep.rs`)
   - `cargo test --lib code_grep --no-fail-fast`
   - `cargo test --lib path_policy --no-fail-fast`
   - `cargo test --test code_grep --no-fail-fast`
   - Full all-target regression trên schema disposable (serial `--test-threads=1`), xác nhận `mcp_http_limits::http_in_flight_limit_and_close`, `code_read_daemon_process`, `worker_startup` và toàn bộ 81+ target **exit 0** (trừ 1 test `#[ignore]` có sẵn `graph_reconciliation::migration_up_down_and_atomic_retry`).
4. Sau khi chạy xong, drop đúng schema disposable do lần chạy tạo ra và xác minh không còn process daemon/worker tạm nào sót lại.

---

## 3. Ranh giới không được vi phạm trong Revision 2

- **Không mở Phase 2:** không thêm `files_without_match`, `count`, `count_matches`, `patterns`, `multiline`, `file_type`, `include_hidden`, `respect_gitignore`, `sort`, `stats`.
- **Không mở Phase 3:** không đăng ký `"code_grep"` vào `src/modules/mcp/server.rs`, không thêm CLI/HTTP endpoint, không populate `symbol_key`.
- **Không chạm `CodeCache`:** `code_grep::grep` tiếp tục không nhận `CodeCache` trong signature.
- **Không bỏ qua MCP workflow:** chạy lại `code_search -> code_read` sau khi sửa code để xác minh symbol/checksum trước khi viết báo cáo.

---

## 4. Tiêu chí hoàn thành Phase 1 (Definition of Done — Revision 2)

1. `truncated` chính xác 100% ở biên `limit` và `max_per_file` (không false-positive khi vừa khớp đúng trần).
2. `SearchIgnoreCache` loại bỏ việc đọc/parse lại `.gitignore`/`.ignore` cho từng file mà vẫn giữ nguyên `FileService` confinement & fail-closed semantics.
3. `scan_file` không cấp phát `Vec<&str>` toàn file khi `context_lines == 0` hoặc `mode == FilesWithMatches`.
4. `tests/code_grep.rs` pass đầy đủ qua production `FileService::resolve_search_scope` + MySQL test schema.
5. Full all-target regression (bao gồm `mcp_http_limits::http_in_flight_limit_and_close`) chạy trong **một lần chạy sạch** trả `exit 0`.
6. Cập nhật `docs/code-grep/phase-1/report.md` (hoặc `report-r2.md` kèm trạng thái **COMPLETED** trong `docs/code-grep/phase-1/revision-1.md` / `revision-2.md`) với log và số liệu pass/fail thực tế.
