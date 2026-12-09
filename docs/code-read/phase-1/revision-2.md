# Code Read Phase 1 — Revision 2

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-1.md`  
> Trạng thái: **IMPLEMENTATION PARTIAL — cần bổ sung evidence và sửa contract trước khi acceptance**

## 1. Kết luận từ report

Phase 1 đã có shared domain và validation bounded cơ bản, nhưng **chưa được đánh dấu PASS đầy đủ**.

Evidence hiện có:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS (existing warnings only)
cargo test --lib code_read ...             PASS — 4 passed
cargo test --test code_read ...            PASS — 1 passed
git diff --check                           PASS
```

Giới hạn còn lại:

```text
Database-backed FileService integration tests: NOT ADDED
Phase 1 full acceptance gate: PARTIAL
CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Revision này hướng dẫn coder hoàn tất **chỉ Phase 1**. Không mở Phase 2 hoặc thêm cache/watcher/MCP/daemon để làm report xanh giả.

## 2. Các việc bắt buộc cần sửa/bổ sung

### 2.1. Bổ sung integration test qua production FileService path

Unit tests hiện chỉ kiểm tra helper và constant; test integration hiện tại chỉ xác nhận bounded constant. Điều này chưa chứng minh được contract quan trọng nhất: `code_read` đọc file thật qua `FileService`, project ID được bind đúng và path policy được áp dụng.

Tạo hoặc mở rộng test target `tests/code_read.rs` để chạy production path:

```text
fixture project/root được tạo theo test boundary
  -> FileService::create_project_root(project_id)
  -> FileService::write_file(project_id, relative_path, content, expected_checksum)
  -> FileService::path_matches_exclude / policy setup nếu cần
  -> code_read::read(&file_service, ReadCodeRequest { project_id, ... })
  -> assert response/error
```

Không dùng `std::fs::write`, `tokio::fs`, hoặc path root trực tiếp trong test để bypass FileService. Nếu fixture helper hiện có boundary riêng, sử dụng helper đó và ghi rõ project scope.

Test tối thiểu phải chứng minh:

1. File hợp lệ được đọc qua đúng `project_id`.
2. Response có content đúng range, path normalized và SHA-256 thực tế.
3. `expected_sha256` đúng cho kết quả `stale_against_expected=false`.
4. `expected_sha256` cũ/khác cho `stale_against_expected=true`, nhưng response vẫn trả checksum hiện tại.
5. `project_id` khác không thể đọc cùng relative path.
6. File missing, read limit và FileService errors không bị nuốt.

### 2.2. Bổ sung test path/security policy qua FileService

Phải kiểm tra các request sau không đọc được source:

```text
../outside.rs
absolute/path.rs
path có NUL/control character
symlink trỏ ra ngoài project root
file không tồn tại
file không phải regular file
file vượt MAX_FULL_FILE_BYTES
```

Mỗi case cần assert error category ổn định, không assert absolute root hoặc raw source trong message. Không biến mọi lỗi thành `InvalidLineRange` hoặc success.

Kiểm tra cả exclusion policy:

```text
1. Cấu hình exclude pattern qua boundary hiện hành.
2. Gọi code_read trên path bị exclude.
3. Assert CodeReadError::ExcludedPath hoặc AppError mapping tương đương.
4. Assert không có bytes source được trả về.
```

### 2.3. Kiểm tra contract error với `AppError`

Report nói đã thêm shared `AppError` mapping, nhưng source hiện tại cần được xác minh rằng adapter-facing boundary thật sự dùng `AppError`, không chỉ định nghĩa `CodeReadError` riêng trong `src/modules/tools/code_read.rs`.

Coder cần:

- Truy tìm các caller/adapter của `code_read::read()`.
- Xác định `CodeReadError` được chuyển sang shared `AppError` ở đúng boundary.
- Nếu chưa có mapping, bổ sung mapping tối thiểu vào application error path hiện hành.
- Không tạo thêm error enum theo từng adapter.
- Không expose `FileServiceError`/database/path root/raw I/O details ra MCP/CLI response.

Acceptance phải chứng minh cùng một lỗi domain có mapping ổn định qua shared error convention. Nếu Phase 1 chưa có adapter caller, ghi rõ mapping boundary được test ở đâu; không claim “AppError mapping” chỉ dựa trên enum tồn tại.

### 2.4. Sửa hoặc khóa rõ line-range semantics

Review implementation hiện tại đặc biệt ở các case boundary:

- File rỗng đang có `total_lines == 0` nhưng response có `start_line=1`, `end_line=1`; phải quyết định và test rõ contract này.
- Range không truyền `end_line` dùng `start + MAX_READ_LINES - 1`; cần test overflow của `u32`.
- Range vượt EOF bị clamp và `truncated=true`; phải giữ behavior nhất quán.
- `end_line < start_line` và line bằng zero phải trả domain error.
- File không có newline cuối phải giữ dòng cuối.
- CRLF không được làm sai số dòng hoặc cắt content ngoài contract.

Khuyến nghị giữ semantics hiện tại nếu không có yêu cầu khác, nhưng phải biến thành integration evidence và ghi rõ trong test names/comments. Nếu thay đổi semantics file rỗng, cập nhật `revision-1.md`/report trước khi claim pass.

### 2.5. Bảo đảm full-file bounded read trước excerpt

Test phải chứng minh file được load qua `FileService::read_file_bounded` trước khi slice, không dùng API read partial hoặc trực tiếp filesystem.

Cần giữ các invariant:

```text
MAX_FULL_FILE_BYTES = 8 MiB hiện tại
MAX_READ_LINES = 300
MAX_READ_RESPONSE_BYTES = 64 KiB
```

Không tăng limit chỉ để test pass. File vượt full-file limit phải fail, không trả partial success. Excerpt vượt response limit mới được `truncated=true`.

### 2.6. Xác minh path normalization không bypass FileService

`normalize_path` có thể normalize slash và reject path components trước khi gọi FileService. Coder phải kiểm tra:

- normalized path vẫn là project-relative;
- không resolve root trực tiếp trong code_read;
- FileService vẫn là authority cuối cùng cho root confinement, symlink và file type;
- không dùng normalization để biến path nguy hiểm thành path hợp lệ ngoài policy;
- response trả path canonical theo contract và test ổn định.

Nếu path policy đã có rule khác với tool-local validation, giữ một source of truth; không nhân bản policy trái ngược nhau.

## 3. Các file cần xem xét

```text
src/modules/tools/code_read.rs
src/modules/tools/mod.rs
src/modules/files/service.rs
src/modules/files/error.rs
src/modules/files/path_policy.rs
src/modules/files/excerpt.rs
src/shared/error/app_error.rs
tests/code_read.rs
```

Chỉ sửa `src/modules/files/service.rs` nếu integration cho thấy thiếu API boundary cần thiết. Không thêm cache, watcher, MCP registry, HTTP route hoặc daemon bridge trong revision này.

## 4. Test matrix bắt buộc

| Nhóm | Case | Evidence cần có |
|---|---|---|
| Happy path | file project hợp lệ | content, range, path, checksum |
| Search handoff | path/start/end/sha từ code_search | đọc đúng symbol excerpt |
| Checksum | expected đúng | `stale_against_expected=false` |
| Stale evidence | expected khác actual | actual checksum + stale true |
| Range | single line, range, omitted end | 1-based inclusive |
| EOF | end vượt file | clamp + truncated |
| Empty | file rỗng | contract total/range rõ ràng |
| UTF-8 | multibyte + byte cap | không cắt giữa code point |
| Newline | LF, CRLF, no final newline | total lines/content đúng |
| Bounds | >300 lines, >64 KiB, >8 MiB | bounded error/truncated đúng loại |
| Path | absolute, `..`, NUL/control | reject qua boundary |
| Root | symlink escape | reject, không leak source |
| Policy | excluded/sensitive file | reject trước trả bytes |
| Isolation | same path, different projects | không cross-project read |
| Errors | missing, permission, DB lookup | shared error mapping, không swallow |

## 5. Validation bắt buộc sau khi sửa

Chạy exact commands và ghi kết quả vào report:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Nếu test phụ thuộc database/project fixture không thể chạy trong môi trường hiện tại:

```text
ghi NOT RUN/BLOCKED cùng nguyên nhân;
không đổi thành PASS;
không đánh dấu Phase 1 full acceptance PASS.
```

Báo cáo phải tách rõ:

```text
passed
failed
ignored
blocked/not run
local evidence
remote CI evidence
```

## 6. Acceptance gate cho Revision 2

Revision 2 chỉ được đóng khi:

```text
1. Có test production FileService path, không bypass filesystem boundary.
2. Có evidence project isolation với cùng relative path.
3. Có evidence exclusion/path/symlink/read-limit policy.
4. Có evidence actual checksum và stale-against-expected.
5. Có evidence line/UTF-8/newline/empty-file semantics.
6. AppError/shared error mapping được xác minh, không chỉ nêu trong report.
7. Không có raw source/secret/path root trong errors hoặc logs.
8. cargo fmt --check, cargo check --all-targets, targeted tests và git diff --check có kết quả trung thực.
9. Không mở hoặc claim CodeCache, TTL, fingerprint, watcher, MCP, HTTP hay daemon.
10. Remote CI và production SLO vẫn giữ NOT VERIFIED/NOT CLAIMED nếu chưa có evidence thật.
```

## 7. Handoff sang Phase 2

Sau khi Revision 2 pass, report phải ghi rõ các artifact Phase 2 được phép dùng:

```text
- ReadCodeRequest/ReadCodeResponse ổn định.
- FileService trả full bounded bytes trước excerpt.
- checksum hiện tại và stale semantics đã có test production path.
- normalized relative path không vượt project boundary.
- test fixture hai project cùng path đã chứng minh isolation.
- chưa có cache hit/miss, TTL, fingerprint hoặc watcher update.
```

Phase 2 mới được mở sau khi các điều kiện trên có evidence; không dùng cache implementation để che lấp thiếu sót của Phase 1.
