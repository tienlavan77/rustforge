# Code Read Phase 1 — Revision 3

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-1.md`, `docs/code-read/phase-1/revision-2.md`  
> Trạng thái: **TARGETED ACCEPTANCE PASS — CẦN CHỐT FULL VALIDATION VÀ HANDOFF TRƯỚC PHASE 2**

## 1. Kết luận từ report hiện tại

Report cho biết Revision 2 đã bổ sung production-path tests qua `FileService` và đạt targeted local evidence:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS (existing warnings only)
cargo test --lib code_read ...             PASS — 4 passed, 0 failed, 0 ignored
cargo test --test code_read ...            PASS — 4 passed, 0 failed, 0 ignored
cargo test --lib app_error ...             PASS — 3 passed, 0 failed, 0 ignored
git diff --check                           PASS
```

Các boundary chính đã có evidence:

```text
- FileService::read_file_bounded là source-read boundary.
- Fixture tạo project/file qua production FileService path.
- Có checksum freshness/stale semantics.
- Có project isolation, exclusion, traversal, missing-file và read-limit tests.
- Có AppError mapping tests.
- Cache/TTL/fingerprint/watcher/MCP/HTTP/daemon chưa mở.
```

Không được đảo status này thành production-wide PASS. Việc còn lại là hoàn tất validation policy, kiểm tra integration với `code_search` metadata và ghi handoff sạch cho Phase 2.

## 2. Mục tiêu Revision 3

Revision 3 chỉ xử lý các mục còn thiếu của Phase 1:

1. Chạy full validation phù hợp với thay đổi.
2. Chứng minh flow `code_search -> code_read` dùng đúng `path/start_line/end_line/sha256`.
3. Rà soát các giới hạn và error mapping không bị suy yếu.
4. Đồng bộ report với evidence thực tế.
5. Đóng Phase 1 bằng một handoff rõ ràng cho Phase 2.

Không thêm:

```text
CodeCache
TTL/sweeper
fingerprint freshness
SourceWatcher update/eviction
MCP tool registration
HTTP route
forgerust-server bridge
```

## 3. Việc coder cần làm

### 3.1. Chạy bổ sung validation còn thiếu

Report hiện chỉ ghi targeted tests. Vì production module và test boundary đã thay đổi, chạy thêm:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
```

Nếu repository có test target search/API liên quan đến line metadata, chạy thêm:

```bash
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Ghi exact command, exit code, số passed/failed/ignored và dependency môi trường. Không biến test không chạy được thành PASS.

Báo cáo phải tách:

```text
passed
failed
ignored
blocked/not run
local evidence
remote CI evidence
```

`cargo check --all-targets PASS` không thay thế cho `cargo test --all-targets`; hai kết quả phải được ghi riêng.

### 3.2. Bổ sung hoặc xác minh test handoff từ `code_search`

Phase 1 được thiết kế để agent dùng metadata từ `code_search`, nhưng report hiện chưa nêu rõ test end-to-end của contract này. Bổ sung test theo production path:

```text
1. Fixture project/file được tạo và ghi qua FileService.
2. File được index theo production parser/index path nếu test harness hỗ trợ.
3. Gọi shared code_search với query bounded.
4. Lấy result.path, result.start_line, result.end_line, result.sha256.
5. Tạo ReadCodeRequest từ chính bốn trường đó.
6. Gọi code_read::read() qua FileService.
7. Assert excerpt đúng symbol/range và actual sha256.
```

Nếu test index/search cần database hoặc worker setup không phù hợp với Phase 1, ghi `BLOCKED` cùng nguyên nhân và tạo test contract bounded bằng fixture metadata rõ ràng; không tự chèn row search bằng SQL riêng chỉ để làm test xanh.

Phải giữ các invariant:

```text
- code_search không trả raw source.
- start_line/end_line là 1-based và bounded.
- sha256 từ search chỉ là expected evidence.
- code_read trả checksum thực tế từ bytes FileService đọc.
- checksum khác nhau => stale_against_expected=true, không trả dữ liệu cũ.
```

### 3.3. Rà soát `ReadCodeResponse` semantics

Kiểm tra implementation và tests phải nhất quán về:

- `path` response là normalized relative path, không phải absolute path.
- `project_id` là context đã bind; không được coi request field là quyền chọn project tùy ý.
- `start_line`/`end_line` là range thực tế sau clamp.
- `total_lines` phản ánh full content đã đọc.
- `truncated=true` chỉ khi range hoặc byte response bị giới hạn.
- File vượt `MAX_FULL_FILE_BYTES` phải trả lỗi, không trả partial source.
- Response không chứa cache fields giả (`cache_hit`) trong Phase 1.

Bổ sung test cho các boundary nếu chưa có evidence:

```text
- start_line == end_line
- omitted start/end
- end_line vượt EOF
- start_line vượt EOF
- start_line/end_line overflow hoặc saturating arithmetic
- empty file
- LF, CRLF và final line không có newline
- UTF-8 multibyte tại response byte boundary
```

Nếu thay đổi behavior của file rỗng hoặc range clamp, cập nhật cả revision plan và report; không âm thầm đổi contract.

### 3.4. Rà soát shared AppError mapping

Report đã ghi AppError mapping tests PASS. Coder cần xác nhận mapping nằm ở đúng application boundary và không tạo thêm adapter-specific error semantics.

Acceptance cần kiểm tra:

```text
CodeReadError/FileServiceError
  -> shared AppError
  -> caller-facing status/code/message
```

Các lỗi path, excluded, invalid range, invalid checksum, read limit và project mismatch phải có mapping ổn định. Error output không được chứa:

```text
absolute project root
DATABASE_URL
Authorization/token/password
raw source content
```

Nếu `CodeReadError` vẫn được giữ làm internal domain error, điều đó được chấp nhận khi có `From`/mapping rõ sang `AppError`; không đổi toàn bộ error architecture chỉ để xóa enum nội bộ.

### 3.5. Rà soát FileService boundary và test fixture

Giữ nguyên các invariant đã pass ở Revision 2:

- Không gọi `std::fs`, `tokio::fs` hoặc `PathBuf` root resolution từ `code_read`.
- Không seed source bằng direct filesystem write trong integration tests.
- Không bỏ qua `path_matches_exclude`/FileService path policy.
- Không đọc cross-project chỉ vì relative path trùng nhau.
- Không làm lộ raw bytes trước khi UTF-8 và bounds validation hoàn tất.

Nếu bổ sung test helper, helper phải tiếp tục dùng `FileService::create_project_root` và `FileService::write_file` hoặc boundary fixture tương đương.

## 4. Các file cần xem xét

```text
src/modules/tools/code_read.rs
src/modules/files/service.rs
src/shared/error/app_error.rs
tests/code_read.rs
tests/search_code.rs
tests/search_api.rs
docs/code-read/report.md
```

Chỉ sửa production code nếu validation phát hiện defect cụ thể. Không sửa code chỉ để thay đổi wording report. Không tạo migration hoặc dependency mới.

## 5. Acceptance matrix Revision 3

| Gate | Trạng thái cần chứng minh |
|---|---|
| Shared domain | `ReadCodeRequest`/`ReadCodeResponse` ổn định, adapter-independent |
| FileService | Mọi source read qua bounded FileService path |
| Security | Path, exclusion, symlink/root và project isolation được test |
| Range | 1-based inclusive, EOF, empty, newline và UTF-8 semantics rõ |
| Checksum | Actual checksum + stale expected semantics đúng |
| Errors | Shared AppError mapping có evidence |
| Search handoff | `path/start_line/end_line/sha256` dùng được để gọi code_read |
| Validation | Full commands chạy thật hoặc ghi blocked/not run |
| Scope | Không claim cache/watcher/MCP/daemon/production SLO |

## 6. Cập nhật `docs/code-read/report.md`

Sau khi coder chạy xong, đồng bộ report:

1. Giữ `Phase 1 shared domain: IMPLEMENTED`.
2. Chỉ đổi `Phase 1 full acceptance gate` thành `PASS` khi full gate có evidence; nếu search handoff hoặc full all-targets chưa chạy, dùng `PASS (targeted local evidence)` hoặc `PARTIAL` đúng thực tế.
3. Ghi exact validation commands và kết quả.
4. Giữ riêng:
   ```text
   Remote CI: NOT VERIFIED
   Production SLO: NOT CLAIMED
   ```
5. Giữ rõ các phase sau:
   ```text
   CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED
   ```
6. Không nói Phase 1 đã có cache hoặc freshness guarantee; fingerprint thuộc Phase 3.

## 7. Definition of Done

Revision 3 được xem là hoàn tất khi:

```text
1. Full validation policy đã chạy hoặc có blocked evidence trung thực.
2. Có test/evidence cho code_search -> code_read metadata handoff, hoặc ghi rõ bị blocked.
3. ReadCodeResponse semantics được test tại các boundary quan trọng.
4. AppError mapping và FileService boundary vẫn được giữ.
5. Không có raw source/secret/root path trong error, log hoặc report.
6. report.md đồng bộ với exact evidence và không overclaim.
7. Không có thay đổi Phase 2+.
```

Nếu tất cả mục trên pass, có thể mở Phase 2. Phase 2 phải bắt đầu từ contract và fixture đã được khóa ở đây; không dùng Phase 2 cache để che lấp thiếu evidence của Phase 1.

## 8. Evidence limitations bắt buộc giữ nguyên

```text
Remote CI exact SHA: NOT VERIFIED nếu chưa chạy đúng SHA.
Production SLO: NOT CLAIMED từ local tests/benchmark.
Phase 4/full project acceptance: không được suy ra từ Phase 1.
Cache freshness: NOT OPENED cho đến Phase 3.
Watcher update: NOT OPENED cho đến Phase 4.
MCP/daemon shared-cache behavior: NOT OPENED cho đến Phase 5/6.
```
