# `file_read` — Revision 1: Kế hoạch triển khai tool đọc file bounded

> Trạng thái: **PLAN — chưa triển khai**  
> Baseline: `docs/code-grep/report.md`, `docs/code-grep/phase-4/report.md`  
> Phạm vi: bổ sung tool đọc nội dung file theo path/range, giữ nguyên `code_read` symbol-only

## 1. Mục tiêu

Thêm `file_read` để agent đọc được nội dung file theo project-relative path và bounded line range, kể cả:

- file chưa được code index;
- symbol không được resolver nhận diện;
- file mới đang nằm trong EditWorkspace overlay;
- nội dung staged Modified/Created;
- file disk bình thường sau FileService validation.

`file_read` không thay thế `code_read`:

- `code_read`: đọc symbol đã index, có checksum/index/publication evidence.
- `file_read`: đọc nội dung theo path/range, không tự tạo symbol key và không giả vờ có index evidence.

Mọi output phải bounded, deterministic, UTF-8 safe, project-scoped và không làm lộ secret/VCS/protected paths.

## 2. Boundary và invariants bắt buộc

- `project_id` lấy từ trusted MCP/session context; không nhận caller override.
- Path là relative project path; reject absolute path, traversal, NUL/control, symlink escape, canonical alias và hard denylist.
- Mọi disk read đi qua `FileService`; không `std::fs` trực tiếp trong MCP handler hoặc live acceptance test.
- Overlay precedence là `EditOverlay > Disk` khi workspace đang được bind đúng project/session.
- Staged `Deleted` trả `file_not_found`, không fallback đọc bytes cũ trên disk.
- Recovery/journal artifacts dưới `.forgerust/edit-transactions` không được coi là source hợp lệ.
- `file_read` không đọc/ghi/evict `CodeCache`, không tạo index row, symbol key, relation hoặc publication evidence.
- Không log raw content, credential, token, secret path, absolute root hoặc full patch/diff.
- `code_read` vẫn symbol-only; không thêm range arguments vào contract hiện tại.

## 3. P0 — Contract request/response

### Request đề xuất

```json
{
  "path": "src/main.rs",
  "start_line": 1,
  "end_line": 80,
  "max_bytes": 65536,
  "include_line_numbers": true
}
```

Quy tắc:

- `path` bắt buộc và normalize trước overlay lookup.
- `start_line`/`end_line` là 1-based, inclusive; nếu không truyền thì dùng bounded default, không đọc vô hạn.
- `end_line >= start_line`; reject range đảo hoặc overflow.
- Giới hạn line span, byte output, path length và request size ở schema/domain.
- `max_bytes` chỉ có thể giảm bounded server limit, không tăng limit server.
- Không cho caller truyền `project_id`, `root`, `workspace_id`, transaction ID hoặc arbitrary filesystem path.

### Response đề xuất

```json
{
  "path": "src/main.rs",
  "start_line": 1,
  "end_line": 80,
  "content": "...",
  "sha256": "...",
  "source": "staged|disk",
  "truncated": false,
  "total_lines": 128,
  "bytes_returned": 4096
}
```

`source` chỉ phản ánh `staged` hoặc `disk`; không dùng response để claim indexed/current publication. Khi file bị staged hoặc changed trong lúc đọc, checksum/snapshot phải nhất quán; không ghép bytes từ hai revision.

Nếu output bị giới hạn, trả metadata `truncated=true` và bounded continuation information theo contract; không tự động đọc tiếp vô hạn. Nếu total line count không được tính an toàn, để `null` thay vì đoán.

## 4. P0 — Domain/FileService implementation

1. Tìm và tái sử dụng primitive FileService cho normalized project-relative read, checksum, root confinement và no-follow policy.
2. Tạo domain request/response riêng cho `file_read`; không nhét range semantics vào `code_read` hoặc code index repository.
3. Tạo snapshot đọc:
   - kiểm tra workspace/session binding;
   - lấy immutable overlay snapshot;
   - nếu có Modified/Created thì đọc staged bytes từ snapshot;
   - nếu Deleted thì trả not found;
   - nếu không có overlay entry thì qua FileService disk read.
4. Parse UTF-8 và line boundaries bounded, hỗ trợ LF/CRLF, Unicode và newline cuối. Không cắt giữa UTF-8 code point.
5. Bảo đảm giới hạn được áp dụng trước khi serialize response; không cấp phát theo input không bounded.
6. Nếu source là staged, không cập nhật CodeCache. Nếu source là disk, vẫn giữ read guard/journal fail-closed hiện có.
7. Map lỗi ổn định: invalid path, project not found, root missing, protected path, file not found, stale/conflict, output too large và recovery required. Không trả absolute filesystem detail.

## 5. P0 — MCP registration và security projection

- Thêm `file_read` vào builtin definitions, handler enum, schema và dispatch theo cùng trusted project-bound policy.
- Xác định rõ `file_read` có phải project-bound stdio-only hay có projection khác; không làm lộ tool trên global/HTTP nếu policy không cho phép.
- Bootstrap/persistence phải idempotent; không duplicate policy khi replay.
- Giữ assertions caller `project_id` override denied, unbound denied, HTTP hidden nếu đó là contract hiện hành.
- Không đưa raw content vào audit log. Audit chỉ ghi tool, project-scoped opaque context, normalized safe path nếu policy cho phép, line/byte counts, source type và outcome.

## 6. P1 — CLI/terminal compact rendering

- `file_read` trả payload đầy đủ cho agent trong bounded contract, nhưng renderer terminal mặc định chỉ hiển thị summary và tối đa 3 dòng preview.
- Trong TTY tương tác: hỗ trợ compact/expanded toggle, cuộn và stale-generation indication theo kế hoạch Phase 5.
- Non-TTY, `--json` và MCP JSON-RPC không chèn ANSI, progress text hoặc preview ngoài payload machine-readable.
- Nếu content không được phép hiển thị hoặc thiếu metadata tin cậy, chỉ hiện metadata bounded.

## 7. P0 — Tests bắt buộc

### Domain/FileService

- Disk file đọc đúng range.
- Modified overlay thắng disk.
- Created overlay đọc được dù disk chưa có.
- Deleted overlay trả not found và không fallback disk.
- Không workspace đọc disk bình thường.
- Cross-project binding fail closed.
- Missing root, active journal/RecoveryRequired và protected path fail closed.
- Absolute/traversal/NUL/symlink/canonical alias bị reject.
- LF/CRLF, Unicode, newline cuối, empty file, one-line file và line range boundary.
- Byte/line/path/request limits và UTF-8 safe truncation.
- CodeCache không bị chạm; journal artifacts không xuất hiện như source.

### MCP/production integration

- Tool schema reject additional properties và caller scope fields.
- Bound stdio dispatch thành công.
- Global/unbound/HTTP policy đúng contract.
- Bootstrap replay không duplicate.
- Response staged có checksum đúng snapshot; disk response có checksum đúng FileService read.
- Mutation sau khi read làm generation cũ stale; không dùng content cũ làm bằng chứng review.

### Regression

- `code_read` symbol-only không đổi.
- `code_grep` overlay precedence không đổi.
- EditWorkspace commit/discard/checksum/recovery không đổi.
- `file_read` không tạo index/relation/publication row.
- Terminal compact rendering không thay payload, bytes staged, checksum hoặc quyền commit.

## 8. Validation gate

Chạy tuần tự sau implementation:

```text
cargo fmt --all --check
cargo check --all-targets
git diff --check
cargo clippy --lib --tests
cargo test --lib file_read --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --test edit_workspace --test code_grep --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu có thay đổi CLI/terminal renderer, thêm pseudo-terminal/non-TTY integration tests. Ghi riêng passed/failed/ignored, local/owned-disposable/remote và không tính ignored là pass.

Sau mỗi source edit phải dùng workflow `code_search -> code_read` với checksum mới cho domain handler, MCP registration, FileService reader và tests. Nếu MCP index unavailable/stale, ghi rõ fallback và chờ refresh trước khi claim source evidence.

## 9. Definition of Done Revision 1

`file_read` chỉ được đánh dấu hoàn tất khi:

1. Đọc được disk, Modified, Created theo đúng overlay precedence và Deleted fail closed.
2. Path/project/root/denylist/no-follow/recovery guards được giữ nguyên.
3. Output bounded, UTF-8 safe, checksum-aware và không claim index/publication evidence.
4. Không caller-controlled project/root/workspace/transaction scope.
5. MCP registration, schema, policy projection và audit redaction pass production tests.
6. `code_read`, `code_grep`, EditWorkspace và CodeCache invariants không regression.
7. Terminal preview/expand chỉ đổi presentation, không đổi wire payload hoặc disk state.
8. Targeted và full validation có exit code cùng passed/failed/ignored counts rõ ràng.

Thiếu production-path evidence, MCP isolation, bounded output hoặc full regression thì giữ workstream **PARTIAL**.
