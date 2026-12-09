# `code_grep` Phase 2 — Revision 6: Production Walker, Filters, Sort/Stats và Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-5.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — fail-closed contract đã có production evidence; behavior parity thực tế và full acceptance còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành

Các revision trước đã hoàn thiện và phải giữ nguyên:

- Sáu mode: `Matches`, `FilesWithMatches`, `FilesWithoutMatch`, `Count`, `CountMatches`, `Files`.
- Multi-pattern, fixed strings, `line_regexp`, `invert_match`.
- `only_matching` với occurrence non-overlapping bounded bởi `max_per_file`/`limit`.
- `Count` đếm logical matching lines; `CountMatches` đếm occurrences.
- Zero-width guard và independent before/after context.
- `UnsupportedOption` cho capability chưa có implementation để request không bị silently ignored.
- FileService confinement, project isolation, hard denylist, overlay precedence, timeout/cancellation và CodeCache isolation.
- Production integration đã xác nhận `paths`/`multi-root`/`multiline` chưa hỗ trợ thì trả lỗi fail-closed qua `code_grep::grep`, không chỉ qua helper unit.
- Validation gần nhất: **19 lib tests**, **5 production integration tests**, `cargo check --all-targets`, fmt và diff check PASS.

### Gap còn lại

Report Revision 5 xác nhận các capability sau vẫn chỉ là fail-closed contract, chưa phải full parity:

1. Multi-root `paths`, overlap dedup và Created-only roots chưa có behavior thật trong FileService walker.
2. `iglob` chưa có production behavior.
3. `file_type`/`type_not` chưa lọc candidate thật.
4. `max_depth`/`max_filesize` chưa áp dụng đầy đủ trong traversal.
5. `include_hidden` và `respect_gitignore=false` chưa configurable thật.
6. Multiline vẫn bị reject có chủ đích vì engine line-bounded chưa map span an toàn.
7. Sort/sort-desc/stats chưa triển khai.
8. Full all-target acceptance chưa chạy sau Revision 5.

### Trạng thái chính xác

Phase 2 vẫn **PARTIAL**. Không được đổi sang `COMPLETED` chỉ vì `UnsupportedOption` tests pass. Revision 6 phải thay thế từng `UnsupportedOption` bằng behavior thật và evidence tương ứng; multiline chỉ được mở nếu chứng minh được bounded span mapping an toàn.

---

## 2. Mục tiêu Revision 6

1. Xây dựng `GrepPlan` immutable chứa toàn bộ scope/filter/sort/stats policy đã validate.
2. Nối `paths` vào traversal thật, hỗ trợ multi-root và dedup.
3. Implement `iglob`, file type/type-not, depth/size, hidden và ignore policy.
4. Implement sort/sort-desc/stats bounded, deterministic.
5. Giữ `UnsupportedOption("multiline")` nếu engine hiện tại không đáp ứng contract; không giả claim parity.
6. Bổ sung production-path integration cho disk và overlay.
7. Chạy full all-target acceptance và append report đúng workflow.

Không mở Phase 3 MCP/CLI/API, không triển khai EditCache production, không sửa `CodeCache`.

---

## 3. Invariants bắt buộc

- Mọi disk read, metadata read và ignore-file read đi qua FileService.
- Mọi path project-relative phải normalize, canonicalize/constrain và no-follow.
- Hard denylist `.git`, `.env*`, private-key names và sensitive suffix luôn thắng mọi user filter.
- `EditOverlay > Disk`: Modified thay disk, Created bổ sung file, Deleted ẩn file.
- Disk và Created overlay chịu cùng glob/type/depth/size/hidden/ignore policy.
- `code_grep` không nhận, đọc hoặc ghi `CodeCache`; không đọc index/graph DB.
- Pattern, path, filter count, depth, filesize, output, memory và thời gian đều bounded.
- `truncated` chỉ true nếu item thực sự bị bỏ hoặc hard bound/cancellation cắt.
- Không lộ absolute root, secret content, credentials, staged checksum hoặc raw sensitive metadata.

---

## 4. Thiết kế `GrepPlan` và candidate pipeline

Tách request normalization khỏi traversal:

```text
GrepRequest
  -> validate scalar/conflicts
  -> normalize path/paths
  -> resolve all scopes via FileService
  -> compile glob/iglob/type policy
  -> configure hidden/ignore/depth/size
  -> compile pattern/matcher
  -> snapshot overlay once
  -> GrepPlan
  -> collect candidates
  -> dedup candidates
  -> sort candidates
  -> apply scan/output limits
```

### Rules

- Validate/resolve toàn bộ request trước scan; một path invalid/denied/missing làm request fail atomically, ngoại trừ Created-only path hợp lệ trong overlay.
- `path` và `paths` loại trừ nhau.
- Normalize slash/backslash trước dedup.
- `GrepPlan` không chứa raw caller root hoặc absolute path trong output.
- Cùng candidate predicate dùng cho disk và overlay.
- Candidate identity là normalized project-relative path.
- Dedup trước sort và trước `limit` để kết quả reproducible.

---

## 5. Implement multi-root walker thật

### 5.1. FileService API

Mở rộng các primitive nội bộ hiện có ở `src/modules/files/search.rs` thay vì cho `code_grep` tự truy cập filesystem:

- resolve nhiều `SearchScope` đã được policy kiểm tra;
- walker nhận depth/hidden/ignore/type/glob policy;
- metadata eligibility bounded;
- trả normalized relative path và traversal error ổn định.

Không cho walker tự mở path bằng `std::fs::read` ngoài `FileService` boundary.

### 5.2. Overlap dedup

Test các case:

```text
paths = [".", "src"]
paths = ["src", "src/lib.rs"]
paths = ["src/lib.rs", "src\\lib.rs"]
```

Expected:

- mỗi disk path xuất hiện đúng một lần;
- Modified/Created overlay chỉ scan một lần;
- Deleted entry không xuất hiện ở bất kỳ root nào;
- sorting/limit áp dụng trên tập đã dedup.

### 5.3. Created-only roots

- Nếu path chưa tồn tại disk nhưng snapshot có Created entry khớp chính xác, cho phép scan.
- Nếu path là directory chưa tồn tại nhưng chỉ có Created children, xác định rõ có cho phép synthetic directory scope hay reject; khuyến nghị cho phép children sau khi prefix/filter được validate.
- Nếu overlay không có entry phù hợp, trả `FileNotFound` theo contract hiện hành.

---

## 6. Implement filter behavior

### 6.1. `glob` và `iglob`

- Compile một lần trong plan.
- `iglob` case-insensitive chỉ cho path filter, không đổi regex `case_mode`.
- Include/exclude/negation ordering deterministic.
- Invalid glob trả `InvalidGlob` trước traversal.
- Áp dụng cho disk, Modified và Created.
- Denylist kiểm tra độc lập trước glob.

Tests:

- `*.rs`, `**/*.RS` với iglob;
- include/exclude và negation;
- invalid glob;
- root-relative matching;
- explicit denylist glob không bypass security.

### 6.2. `file_type`/`type_not`

Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc abstraction đã kiểm chứng.

- `file_type`: OR giữa type names.
- `type_not`: exclusion sau include.
- Unknown type trả `InvalidFileType` trước scan.
- `Files` lọc bằng path/type metadata mà không đọc content.
- Created path phân loại từ path/type policy, không yêu cầu metadata disk.
- Test Rust, Markdown, JSON, include + exclusion, unknown type và overlay.

### 6.3. `max_depth`

- Dùng depth chính thức của walker từ từng root.
- Validate `1..=32`; reject zero/over-cap.
- Root file vẫn hợp lệ.
- Multi-root có depth riêng nhưng candidate identity chung theo project-relative path.
- Test boundaries 1, 2, 32, nested dirs và Created entries.

### 6.4. `max_filesize`

- Default 2 MiB, hard cap 10 MiB.
- Reject zero/over-cap.
- Disk: metadata check trước bounded read.
- Modified/Created: `content.len()` check trước scanner.
- `Files`: metadata/overlay length check không đọc content.
- Stats không tính bytes của candidate bị size-filter.

### 6.5. Hidden và gitignore

`include_hidden`:

- `false`: loại hidden file/dir trong traversal.
- `true`: cho phép hidden hợp lệ.
- Explicit hidden path giữ semantics Phase 1 nếu không denied.
- `.git`, `.env*`, private keys và sensitive suffix vẫn hard deny.

`respect_gitignore`:

- `true` mặc định: dùng `.gitignore`/`.ignore` qua FileService và SearchIgnoreCache.
- `false`: bỏ ignore decision nhưng giữ confinement, denylist, hidden, size, binary, limits và timeout.
- Ignore cache phải key theo policy execution; không reuse decision sai giữa true/false.
- Ignore symlink ngoài root vẫn fail-closed.

---

## 7. Implement sort/sort-desc/stats

### 7.1. Sort

Tạo key trước apply global limit:

```rust
enum SortKey {
    Path(String),
    Modified(SystemTime),
    Traversal(usize),
}
```

- `path`: ASC default; Matches tie-break `(path, line, column)`.
- `modified`: mtime disk qua boundary; overlay có tie-break deterministic, không lấy current time trong callback.
- `none`: traversal order, document rõ không deterministic giữa filesystem.
- `sort_desc`: đảo sau tie-break.
- Tất cả mode phải dùng output ordering nhất quán.

Tests equal mtime, duplicate roots, overlay/disk và asc/desc.

### 7.2. Stats

Khi `stats=true`, trả:

```rust
pub struct GrepStats {
    pub files_scanned: usize,
    pub files_matched: usize,
    pub bytes_searched: u64,
    pub overlay_files_scanned: usize,
    pub elapsed_ms: u64,
}
```

Rules:

- `bytes_searched`: chỉ bytes thực sự scanner nhận.
- `overlay_files_scanned`: Modified/Created thực sự scan; Deleted không tính.
- `files_matched`: document riêng cho từng mode.
- `elapsed_ms`: telemetry, không assert exact value.
- Không giữ unbounded per-file telemetry và không leak sensitive metadata.

---

## 8. Multiline decision gate

### Nếu engine hỗ trợ

- Kiểm tra API/version thực tế trong `Cargo.lock`.
- Chứng minh mapping span -> line/column/context bounded.
- Implement multiline/dotall với max filesize, regex size/dfa limit, timeout và cancellation.
- Test cross-line, dotall, CRLF, no-final-newline, disk và overlay.

### Nếu engine không hỗ trợ an toàn

- Giữ `UnsupportedOption("multiline")`.
- Không nối file lớn vào String không bounded.
- Ghi rõ limitation trong report.
- Không đánh dấu full `rg` parity `COMPLETED` nếu multiline là acceptance bắt buộc.

---

## 9. Test matrix

### Unit

- multi-root normalize/atomic errors/overlap dedup;
- glob/iglob include/exclude/negation/invalid;
- type/type-not/unknown type;
- depth and filesize boundaries;
- hidden and gitignore policies;
- sort/sort-desc tie-break;
- stats counters;
- multiline success hoặc stable UnsupportedOption;
- exact limit/max-per-file/truncated.

### Production integration (`tests/code_grep.rs`)

- multiple/overlapping roots;
- Created-only path;
- iglob/type/depth/size;
- hidden and gitignore true/false;
- disk + Modified/Created/Deleted under filters;
- all six modes;
- sort/stats;
- project isolation through paths/globs/overlay.

### Regression

- Giữ 19 lib tests và 5 integration tests hiện có.
- Chạy lại Phase 1 security/overlay/timeout tests.
- Xác nhận không có CodeCache dependency/reference từ code-grep.

---

## 10. Validation và report workflow

Trước khi viết hoặc cập nhật report:

1. Đọc `docs/code-grep/phase-2/report.md` hiện tại.
2. Tóm tắt status, implemented scope, evidence, failures, ignored tests, limitations và remaining gaps.
3. So sánh implementation/evidence mới với summary; không ghi phần cũ như phần mới.
4. Viết section `Revision 6 — <date>` chỉ gồm thay đổi và evidence mới.
5. Append section vào `report.md`, giữ nguyên toàn bộ lịch sử.
6. Không claim `COMPLETED` từ targeted tests khi full acceptance còn thiếu.

Targeted checks:

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo clippy --lib --tests
git diff --check
```

Full gate:

- Full all-target trên schema disposable mới, serial `--test-threads=1`.
- Giữ `LOCK TABLES` tối thiểu nếu HTTP test cần.
- Không để `FORGERUST_CONFIG_FILE` ngoài ý muốn lọt vào worker harness.
- Ghi pass/fail/ignored và exact exit code riêng.
- Cleanup schema/root/process thuộc run.
- Không cộng các lần chạy riêng thành aggregate PASS.

---

## 11. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Multi-root/dedup, iglob, type/type-not, depth/size, hidden/ignore policy có behavior production trên disk và overlay.
2. Sort/sort-desc/stats có contract/test ổn định.
3. Existing occurrence/count/context semantics không regression.
4. Multiline được implement an toàn hoặc documented unsupported contract được project chấp nhận; nếu full parity bắt buộc thì phải implement thật.
5. Sáu mode có unit và production integration coverage.
6. Security, project isolation, bounds, timeout/cancellation pass.
7. Phase 1 baseline pass.
8. Full all-target exit `0`, ignored tests báo cáo riêng.
9. `report.md` có summary report cũ trước section mới và exact Revision 6 evidence.

---

## 12. Ranh giới Phase 3/4

Không làm trong Revision 6:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapter và symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
