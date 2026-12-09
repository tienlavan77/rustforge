# `code_grep` Phase 2 — Revision 3: Traversal Filters, Full Occurrences và Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-2.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — pattern flags/context đã có core semantics; traversal filters, multiline, sort/stats và full acceptance còn thiếu**

---

## 1. Kết luận sau Revision 2

### Đã hoàn thành — không triển khai lại

- Sáu mode domain đã có: `Matches`, `FilesWithMatches`, `FilesWithoutMatch`, `Count`, `CountMatches`, `Files`.
- Multi-pattern OR bounded và fixed-string escaping.
- `line_regexp` với whole-line semantics.
- `invert_match` ở line predicate.
- `only_matching` contract và output bounded cơ bản.
- `multiline`/`multiline_dotall`/`crlf` fields và validation; `multiline_dotall` không thể dùng độc lập.
- Independent `before_context`/`after_context` override `context_lines`.
- Summary modes đếm toàn file trong bounds, không bị cap bởi output `Matches`.
- FileService boundary, project isolation, denylist, overlay precedence, timeout/cancellation và CodeCache isolation.
- Validation hiện tại: 18 lib `code_grep` tests, 4 production integration tests, check/format/diff PASS.

### Gap còn lại theo report

1. **Multiline matching thực tế chưa có**; hiện request bị reject có chủ đích.
2. **`paths`/multi-root dedup** chưa nối vào FileService walker.
3. **`iglob`** chưa triển khai traversal semantics.
4. **`file_type`/`type_not`** chưa lọc candidate.
5. **`max_depth`/`max_filesize`** chưa áp dụng đầy đủ ở traversal.
6. **`include_hidden`/`respect_gitignore`** chưa configurable.
7. **Sort/sort-desc/stats** chưa triển khai.
8. **`only_matching`** mới trả occurrence bounded đầu tiên trên mỗi dòng, chưa trả đủ occurrence theo `max_per_file`.
9. Chưa chạy full all-target acceptance sau toàn bộ thay đổi Phase 2.

Revision 3 xử lý các gap trên, theo thứ tự an toàn bên dưới. Không mở Phase 3 MCP/CLI/API và không triển khai EditCache production.

---

## 2. Invariants bắt buộc giữ nguyên

- Mọi disk read, metadata và ignore-file read phải đi qua FileService boundary.
- `project_id` luôn được bind từ trusted context; không nhận root/project override từ caller.
- Không follow symlink; giữ `O_NOFOLLOW`, canonical confinement và kiểm tra handle hiện tại.
- Denylist `.git`, `.env*`, private-key names và sensitive suffixes là hard deny; không option nào được bypass.
- `include_hidden=true`, `respect_gitignore=false`, `glob`, `iglob`, `file_type` và overlay Created đều không được mở khóa denylist.
- `EditOverlay > Disk`; `Modified` thay disk, `Created` bổ sung file, `Deleted` ẩn file; cùng filter phải áp dụng cho disk và overlay.
- `code_grep` không nhận, đọc hoặc ghi `CodeCache` và không truy cập index/graph database.
- Pattern/file/result/context/depth/size/time đều bounded; timeout/cancellation vẫn cooperative.
- Kết quả exact-boundary không được đánh dấu `truncated` nếu không có item bị bỏ.

---

## 3. A — Hoàn thiện `only_matching` và occurrence counting

### 3.1. Tách line match và occurrence match

Hiện `only_matching` mới trả occurrence đầu tiên trong một dòng. Sửa nội bộ để phân biệt:

```rust
struct LineScan {
    matched: bool,
    line_match_count: usize,
    occurrences: Vec<Occurrence>,
}

struct Occurrence {
    start: usize,
    end: usize,
    text: String,
}
```

Rules:

- `Count` đếm một lần cho mỗi logical line có predicate match.
- `CountMatches` đếm mọi occurrence non-overlapping theo semantics matcher.
- `Matches + only_matching` trả từng occurrence, với line/path/column riêng hoặc schema đã chốt; không làm mất occurrence chỉ vì occurrence trước đó cùng line.
- `max_per_file` và global `limit` phải áp dụng rõ ràng trên occurrence output trong `only_matching`; summary counts phải tiếp tục phản ánh toàn bộ file bounded, không bị output cap.
- Empty match/zero-width regex phải có guard để callback tiến lên và không lặp vô hạn.
- Fixed-string repeated occurrences, Unicode, CRLF và pattern OR phải có tests.
- `invert_match + only_matching` tiếp tục reject bằng `IncompatibleOptions`.

### 3.2. Output và context

- Mỗi occurrence trả text bounded; `max_columns` vẫn áp dụng cho output line/window.
- Context chỉ xuất hiện một lần cho cùng logical match line; không nhân bản context cho từng occurrence.
- Columns phải là 1-based byte columns theo contract hiện hành; test multi-byte UTF-8 và CRLF.
- `matched_substrings` phải có serde default/backward-compatible behavior nếu response trước đó đã được sử dụng.

---

## 4. B — Multi-root traversal và dedup

### 4.1. Resolve trước khi scan

Tạo bước normalize/resolve toàn bộ `paths` trước `spawn_blocking` hoặc truyền các `SearchScope` đã được validate vào task:

```text
request.path / request.paths
  -> reject path + paths conflict
  -> normalize each path
  -> FileService resolve each scope
  -> deduplicate normalized roots
  -> build GrepPlan
  -> snapshot overlay once
  -> scan
```

Một path invalid, denied, symlink-outside hoặc missing không được biến request thành partial success. Với Created-only path chưa có disk, chỉ cho phép nếu overlay snapshot có Created phù hợp.

### 4.2. Overlap và deterministic output

- `.` + `src`, `src` + `src/lib.rs` hoặc duplicate path không được trả cùng file nhiều lần.
- Dedup theo normalized project-relative path sau walker, trước `limit`/sort.
- Overlay entry chỉ xử lý một lần dù nhiều roots bao phủ.
- Path root file phải hoạt động như Phase 1; root directory phải giữ hidden/ignore/security policy.
- Thêm tests production async cho một path, nhiều paths, overlapping roots và Created-only path.

### 4.3. `iglob`

- Compile `iglob` một lần với case-insensitive matching, không làm thay đổi case mode của regex.
- Include/exclude ordering và negation phải deterministic.
- Invalid glob trả `InvalidGlob`; không âm thầm bỏ filter.
- Cùng glob/iglob filter áp dụng cho disk, Modified và Created.
- Denylist được chạy độc lập trước glob decision.

---

## 5. C — File type, depth, size, hidden và ignore policy

### 5.1. File type

Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc helper tương đương đã được kiểm chứng; không tự duy trì extension map giản lược.

- `file_type`: OR giữa các type.
- `type_not`: loại trừ sau include.
- Chỉ `type_not`: mọi candidate khác type bị loại trừ.
- Unknown type fail trước traversal với `InvalidFileType`.
- `Files` lọc bằng metadata/type mà không đọc content.
- Disk và overlay Created phải dùng cùng type decision; Created path không có metadata disk cần xác định type từ path/name hoặc reject rõ ràng theo contract.

### 5.2. `max_depth`

- Dùng walker depth chính thức hoặc filter entry tương đương; không tính depth bằng string prefix không chuẩn hóa.
- Document depth từ từng search root; root file không bị loại nhầm.
- Bounds 1..32; reject zero/over-cap.
- Multi-root: mỗi root có depth bắt đầu riêng, nhưng output dedup theo project-relative path.
- Test boundaries 1, 2, 32, nested dirs, root file và overlay Created.

### 5.3. `max_filesize`

- Default giữ 2 MiB; hard cap 10 MiB.
- Reject zero và giá trị vượt hard cap.
- Metadata size phải được kiểm tra trước allocation/read disk.
- Overlay Modified/Created `content.len()` phải qua cùng bound trước scanner.
- `Files` filter metadata không đọc content; content modes skip oversize.
- Stats không tính bytes của candidate bị size-filter trước scan.
- Test default/custom/hard-cap, disk/overlay, binary/oversize combination.

### 5.4. `include_hidden`

- Default `false`: hidden file/directory hợp lệ bị loại khi traversal.
- `true`: cho phép `.github`, `.config` và hidden hợp lệ.
- `.git`, `.env`, `.env.*`, sensitive suffix và private-key names vẫn hard deny.
- Explicit hidden `path` giữ semantics Phase 1 nếu không thuộc denylist.
- Overlay Created phải qua cùng hidden decision.

### 5.5. `respect_gitignore`

- Default `true`: giữ `.gitignore`/`.ignore` behavior và cache bounded hiện có.
- `false`: bỏ ignore matching tùy chọn, không bỏ path confinement, hidden policy, hard deny, size/binary/limit/timeout.
- `SearchIgnoreCache` phải gắn với policy của một execution; không tái sử dụng decision từ mode `true` sang `false`.
- Ignore file symlink ngoài root vẫn fail-closed khi policy `true`; policy `false` không được khiến thư viện tự mở ignore file.
- Test nested ignore, negation, ignored directory pruning, overlay Created và cả hai policy.

---

## 6. D — Multiline thực tế hoặc contract limitation rõ ràng

### 6.1. Ưu tiên dùng API engine có sẵn

Trước khi tự viết scanner:

1. Kiểm tra phiên bản `grep-regex`/`grep-searcher` trong `Cargo.lock`.
2. Xác định API hỗ trợ multiline và binary detection bounded.
3. Kiểm tra cách mapping match span về line/column.
4. Viết fixture nhỏ cho single-line, cross-line, dotall, CRLF và no-final-newline.

Không ghép cả file/repository vào một String không giới hạn để giả lập multiline.

### 6.2. Nếu engine hỗ trợ

- Compile matcher với multiline flag và dotall chỉ khi requested.
- Giữ `max_filesize`, regex size/dfa limits và 5s timeout.
- Match xuyên dòng phải có contract:
  - line/column là vị trí bắt đầu;
  - text là bounded match window;
  - context dựa trên logical lines;
  - count semantics là line-start hoặc occurrence theo mode.
- Check cancellation trong mỗi match/block.
- Test pathological regex và large bounded file.

### 6.3. Nếu engine không hỗ trợ an toàn

Không giả lập để claim parity. Giữ request rejection có mã lỗi rõ ràng như `UnsupportedOption("multiline")`, cập nhật schema/report và ghi limitation. Khi đó Phase 2 chỉ được COMPLETED nếu definition của project cho phép documented unsupported feature; nếu full parity là bắt buộc, giữ trạng thái PARTIAL và mở revision tiếp theo.

---

## 7. E — Sort, sort-desc và stats

### 7.1. Sort

Tạo sort key ổn định trước apply limit:

- `path`: path ASC, default; Matches tie-break `(path, line, column)`.
- `modified`: mtime disk qua metadata boundary; overlay dùng rule deterministic, không dùng `Instant::now()` mỗi callback.
- `none`: giữ traversal order và ghi rõ không deterministic giữa filesystem khác nhau.
- `sort_desc`: đảo key sau tie-break, không đảo từng mode riêng.
- Apply `limit` sau sort để kết quả bounded và reproducible.
- Test equal mtime, duplicate roots và disk/overlay ordering.

### 7.2. Stats

Khi `stats=true`, trả block bounded:

```rust
pub struct GrepStats {
    pub files_scanned: usize,
    pub files_matched: usize,
    pub bytes_searched: u64,
    pub overlay_files_scanned: usize,
    pub elapsed_ms: u64,
}
```

- `bytes_searched` chỉ tính content thực sự scanner nhận.
- `overlay_files_scanned` chỉ tính Modified/Created được scan; Deleted không tính.
- `files_matched` dùng semantics mode đã document.
- `elapsed_ms` chỉ telemetry, không assert exact value.
- Không expose absolute path, raw mtime, checksum overlay hoặc secret.
- Stats phải được cập nhật bounded, không giữ toàn bộ per-file history.

---

## 8. Test matrix Revision 3

### Unit tests

- Full repeated occurrences: fixed string, regex, multi-pattern, UTF-8, CRLF.
- Zero-width regex guard.
- Multi-root path normalization/overlap dedup.
- iglob include/exclude/negation/invalid.
- file type/type-not/unknown type.
- max depth boundary and max filesize hard cap.
- hidden/ignore policy combinations.
- sort/sort-desc tie-break and stats counters.
- multiline supported path or explicit unsupported error path.
- exact limit/max-per-file/truncated semantics.

### Production integration tests (`tests/code_grep.rs`)

- Multi-root and overlapping roots in one project.
- `iglob`, file type/type-not and depth/size filters.
- Hidden and `respect_gitignore` true/false.
- Created/Modified/Deleted overlay under each relevant filter.
- All six modes with filters and project isolation.
- Stats response bounded and no sensitive metadata.
- Multiline success or stable unsupported error, according to engine capability.

### Regression

- Keep all 18 existing lib tests and 4 integration tests.
- Run Phase 1 full baseline behavior, especially denylist, symlink, overlay and timeout tests.
- Confirm no `CodeCache` import/reference in code-grep module.

---

## 9. Files expected to change

- `src/modules/tools/code_grep.rs`: occurrences, multi-root plan, mode output, sort/stats, multiline or unsupported-option handling.
- `src/modules/files/search.rs`: walker depth/hidden/ignore/type/size primitives while preserving FileService confinement.
- `src/modules/files/model.rs` / `error.rs`: only if new scope/filter/error domain is required.
- `tests/code_grep.rs`: production-path integration coverage.
- `src/modules/tools/code_grep.rs` tests: unit matrix above.
- `docs/code-grep/phase-2/report.md`: exact evidence and acceptance status.

Do not modify MCP server/registry/session or EditCache implementation in this revision.

---

## 10. Validation and acceptance gate

### Targeted checks

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo clippy --lib --tests
git diff --check
```

### Full acceptance

1. Run full all-target regression on a new disposable schema, serial `--test-threads=1`.
2. Keep the minimal `LOCK TABLES` privilege required by the existing HTTP test.
3. Prevent accidental inherited `FORGERUST_CONFIG_FILE` in worker harness.
4. Record pass/fail/ignored separately, exact exit code and log paths.
5. Cleanup only schema/root/process owned by the run.
6. Do not infer Phase 2 PASS from targeted tests or from the Phase 1 baseline.

### Definition of Done

Phase 2 may be marked `COMPLETED` only when:

- `only_matching` returns all bounded occurrences with correct counts;
- multi-root, iglob, type, depth, size, hidden and ignore filters work on disk and overlay;
- sort/sort-desc/stats have stable tested semantics;
- multiline is implemented safely, or the documented unsupported contract is explicitly accepted by the project plan;
- all six modes have domain and production integration coverage;
- Phase 1 regression remains green;
- full all-target acceptance exits `0` with ignored tests reported separately;
- `report.md` contains exact evidence and no unsupported claims.

---

## 11. Ranh giới Phase 3

Không làm trong Revision 3:

- MCP descriptor/registration cho `code_grep`.
- `Session`/`ToolRegistry` wiring.
- JSON schema runtime hoặc `valid_arguments` changes.
- CLI/HTTP adapters.
- `include_symbols`/database symbol enrichment.
- EditCache/EditWorkspace production integration.

Sau Revision 3 và Phase 2 acceptance, Phase 3 mới đăng ký MCP tool trên domain contract đã ổn định.
