# `code_grep` Phase 2 — Revision 1: Full `rg` Parity trong Domain Core

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/plan.md`, `docs/code-grep/report.md`, `docs/code-grep/phase-1/report.md`  
> Trạng thái: **KẾ HOẠCH — chưa triển khai**

---

## 1. Mục tiêu Phase 2

Mở rộng domain engine `modules::tools::code_grep` từ 3 mode cốt lõi của Phase 1 lên nhóm mode/options tương đương `rg`, nhưng vẫn giữ nguyên toàn bộ security boundary, output bounds và overlay semantics đã được Phase 1 nghiệm thu.

Phase 2 chỉ thay đổi **shared domain + FileService search primitives + unit/integration tests cần thiết**. Chưa đăng ký MCP tool, chưa sửa `Session`/`ToolRegistry`/MCP descriptors và chưa triển khai `EditCache` production; các việc đó lần lượt thuộc Phase 3 và Phase 4.

### Definition of success

Sau Phase 2, cùng một `GrepRequest` domain phải biểu diễn được:

- sáu mode: `matches`, `files_with_matches`, `files_without_match`, `count`, `count_matches`, `files`;
- nhiều pattern và toàn bộ nhóm pattern flags đã cam kết;
- nhiều path, glob/iglob, file type, max depth, max filesize;
- hidden/ignore policy có cấu hình nhưng denylist ForgeRust không thể bị vô hiệu hóa;
- context trước/sau độc lập;
- sort, stats và output bounds deterministic;
- kết quả từ disk và `EditOverlay` có cùng semantics lọc/match/count;
- không có regression đối với 333 passed / 0 failed / 1 ignored của Phase 1.

---

## 2. Invariants không được thay đổi

### 2.1. Project và filesystem

- `project_id` vẫn phải đến từ trusted caller/context; domain không cho caller override project root.
- Mọi `path`/`paths` đều là project-relative, normalize qua `path_policy`, reject absolute, traversal, control/NUL và symlink ngoài root.
- `FileService` vẫn là boundary duy nhất mở file disk và đọc ignore files.
- Không follow symlink trong traversal; mọi TOCTOU defense hiện có (`O_NOFOLLOW`, metadata/handle confinement, denylist canonical alias) phải giữ nguyên.
- Security denylist là denylist cứng, không bị bypass bởi `include_hidden`, `respect_gitignore=false`, glob/iglob, file type hoặc overlay.
- `.git`, `.env`/`.env.*`, private-key names và sensitive suffixes luôn bị chặn.

### 2.2. Cache, overlay và indexing

- `code_grep` không nhận, đọc hoặc ghi `CodeCache`.
- `OverlaySnapshot` được snapshot một lần cho mỗi execution; overlay precedence là `Modified/Created > Disk`, `Deleted` ẩn disk.
- Cùng một bộ filter phải áp dụng cho disk và Created overlay.
- `base_sha256`/`staged_sha256` chỉ là metadata, không dùng để bypass path/security policy.
- Không truy cập database index/graph để thực hiện grep; `symbol_key`/symbol enrichment giữ ngoài Phase 2 nếu plan không mở rộng rõ ràng.

### 2.3. Resource safety

- Pattern count/length, glob/path/type count, regex memory, file size, result count, columns, context, depth và timeout đều bounded.
- Hard max file size vẫn là 10 MiB; default giữ 2 MiB.
- Binary detection phải nhất quán cho disk và overlay trong các mode đọc content.
- `spawn_blocking` + cooperative cancellation + timeout 5 giây vẫn bao toàn execution.
- Không xây dựng output hoặc đọc thêm file sau khi đã chứng minh vượt `limit`.
- `truncated` chỉ true khi có item bị bỏ vì limit/cap/timeout/bound, không false-positive.

---

## 3. Contract domain cần mở rộng

Thay đổi contract phải backward-compatible với request/response Phase 1 hoặc có migration rõ trong cùng revision.

### 3.1. `GrepMode`

Bổ sung:

```rust
FilesWithoutMatch,
Count,
CountMatches,
```

Giữ nguyên:

```rust
Matches,
FilesWithMatches,
Files,
```

Semantics:

| Mode | Pattern | Nội dung trả về | `limit` tính trên |
| --- | --- | --- | --- |
| `Matches` | bắt buộc | từng dòng match, context tùy chọn | match items |
| `FilesWithMatches` | bắt buộc | mỗi file có ít nhất một match | file summaries |
| `FilesWithoutMatch` | bắt buộc | mỗi file không có match | file summaries |
| `Count` | bắt buộc | một summary/file với số dòng match | file summaries |
| `CountMatches` | bắt buộc | một summary/file với tổng occurrence match | file summaries |
| `Files` | không nhận pattern | file hợp lệ, không đọc content | file summaries |

Không dùng `pattern`/`patterns` trong `Files`; mọi mode khác phải có chính xác một nguồn pattern (`pattern` hoặc `patterns`).

### 3.2. Pattern contract

Mở rộng `GrepRequest`:

```rust
pub patterns: Vec<String>,
pub line_regexp: bool,
pub invert_match: bool,
pub only_matching: bool,
pub multiline: bool,
pub multiline_dotall: bool,
pub crlf: bool,
```

Khuyến nghị dùng một abstraction nội bộ thay vì ép mọi tính năng vào `RegexMatcher` đơn lẻ:

```rust
struct CompiledPatterns {
    matcher: RegexMatcher,
    original_count: usize,
    multiline: bool,
    line_regexp: bool,
    invert_match: bool,
    only_matching: bool,
}
```

Rules:

- `pattern` và `patterns` không được cùng có giá trị.
- `patterns` có tối đa 16 item, mỗi item 1..512 bytes; tổng pattern input cũng phải bounded.
- `fixed_strings` áp dụng cho mọi pattern.
- `line_regexp` tương đương toàn dòng (`^...(?:\r?\n)?$`) nhưng không phá CRLF semantics.
- `invert_match` trả dòng không khớp; `FilesWithoutMatch`/`Count` phải dùng cùng predicate nhưng không đảo nhầm file-level result.
- `only_matching` trả phần substring match, có schema rõ ràng cho nhiều occurrence trên cùng dòng; không làm thay đổi `count` (đếm dòng) và `count_matches` (đếm occurrence).
- `multiline` chỉ bật khi explicit; multiline output phải có line/column ổn định và vẫn bounded.
- `multiline_dotall` chỉ hợp lệ khi `multiline=true`.
- `crlf` phải được kiểm thử riêng với LF, CRLF và file không có newline cuối.
- Regex compile failure trả `InvalidPattern`; không leak regex internals vượt error contract cần thiết.

### 3.3. Paths và file filters

Mở rộng request:

```rust
pub paths: Vec<String>,
pub iglob: Vec<String>,
pub file_type: Vec<String>,
pub type_not: Vec<String>,
pub max_depth: Option<usize>,
pub max_filesize: Option<u64>,
pub include_hidden: bool,
pub respect_gitignore: bool,
```

Rules:

- `path` và `paths` loại trừ lẫn nhau. Nếu dùng `paths`, resolve/validate từng phần tử trước khi scan.
- Dùng `WalkBuilder::max_depth` với depth tính ổn định từ từng search root; test root file, root directory và nhiều roots.
- `max_filesize=None` dùng default 2 MiB; giá trị vượt 10 MiB bị `InvalidRequest`.
- `iglob` là case-insensitive version của `glob`; compile error trả `InvalidGlob`.
- `file_type`/`type_not` dùng bảng type chuẩn của `ignore::types`; unknown type trả `InvalidFileType`, không âm thầm trả 0 kết quả.
- `include_hidden=true` chỉ mở hidden hợp lệ; không mở denylist cứng.
- `respect_gitignore=false` bỏ ignore rules tùy chọn nhưng vẫn dùng denylist, path confinement, size/binary/result/time bounds.
- Ignore cache phải phân biệt policy có/không tôn trọng ignore để không tái sử dụng decision sai giữa executions.
- Với overlay Created, áp dụng cùng path prefix, hidden, glob/iglob, type và depth filter như disk.

Nên giữ `SearchIgnoreCache` per execution và mở rộng key/policy nếu cần; không tạo global mutable cache.

### 3.4. Context

Bổ sung fields:

```rust
pub before_context: Option<usize>,
pub after_context: Option<usize>,
```

Validation:

- Mỗi field 0..10.
- `context_lines` là default cho cả hai phía.
- `before_context`/`after_context` override riêng phía tương ứng.
- Context chỉ áp dụng cho `Matches`; các mode summary không trả context.
- Context lines phải deduplicate/merge đúng khi match gần nhau, không vượt `max_columns` và không vượt output bounds.

### 3.5. Sorting và stats

Bổ sung:

```rust
pub sort: SortMode, // Path, Modified, None
pub sort_desc: bool,
pub stats: bool,
```

`Stats` nên là response field optional:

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

- `path`: path ASC deterministic, default.
- `modified`: disk mtime theo metadata; overlay entries deterministic ưu tiên mới nhất theo contract đã chọn, không dùng wall-clock không ổn định.
- `none`: traversal order bounded và ghi rõ không deterministic giữa filesystem khác nhau.
- `sort_desc` đảo sau khi tạo key ổn định.
- Stats không được vượt limit, không leak absolute paths hoặc secret metadata.
- `elapsed_ms` chỉ là telemetry, không dùng làm assertion correctness.

---

## 4. Kế hoạch engine implementation

### 4.1. Chuẩn hóa request

Tạo bước normalize riêng trước filesystem traversal:

```text
GrepRequest
  -> validate scalar bounds
  -> normalize pattern/patterns
  -> normalize path/paths
  -> compile glob/iglob/type filters
  -> resolve search roots
  -> snapshot overlay
  -> GrepPlan
```

`GrepPlan` immutable, chứa toàn bộ matcher/filter/bounds đã compile. Không để callback tự đọc request raw hoặc tự diễn giải default khác nhau giữa mode.

### 4.2. Tách scan predicate khỏi output mode

Tạo abstraction nội bộ:

```rust
struct FileScanResult {
    matched_lines: usize,
    match_occurrences: usize,
    matches: Vec<GrepMatch>,
    is_binary: bool,
    bytes_searched: u64,
}
```

Mỗi file chỉ scan một lần; mode builder quyết định:

- `FilesWithMatches`: emit nếu `matched_lines > 0`;
- `FilesWithoutMatch`: emit nếu `matched_lines == 0`;
- `Count`: emit `matched_lines`;
- `CountMatches`: emit `match_occurrences`;
- `Matches`: emit bounded `GrepMatch`;
- `Files`: không gọi content scanner.

Binary policy phải nhất quán: `Files` có thể liệt kê binary như `rg --files`; content modes bỏ binary và phải xác định rõ binary được xem là “without match” hay bị skip khỏi summary. Chọn một semantics, ghi vào response/report và test cả disk/overlay.

### 4.3. Multi-pattern và occurrence counting

- Compile patterns một lần cho execution.
- `count` đếm dòng thỏa predicate, mỗi dòng tối đa 1.
- `count_matches` đếm mọi occurrence không overlap theo semantics `grep-matcher`; test pattern lặp trên cùng dòng.
- `only_matching` phải trả từng occurrence trong line, nhưng áp dụng `max_per_file`/`limit` bounded.
- `invert_match` không được đếm binary/context line như match.
- Regex/multiline callback phải có checkpoint cancellation ở mỗi line/match block.

### 4.4. Multi-root traversal

- Resolve từng `paths` qua FileService trước khi spawn blocking hoặc chuyển normalized `SearchScope` đã validated vào task.
- Deduplicate normalized path nếu hai paths overlap; không trả file hai lần.
- Một path denied/invalid làm request fail atomically, không scan một phần rồi trả success.
- `Files` và summary modes phải sort/deduplicate cùng cách.
- Overlay entry chỉ được đưa vào một lần dù nhiều roots cùng bao phủ.

### 4.5. Resource accounting

- `limit` áp dụng sau dedup và trước serialize output.
- `max_per_file` chỉ áp dụng match items/occurrences theo contract mode, không làm mất count chính xác nếu summary mode cần scan đủ file trong bounds.
- `max_filesize` áp dụng disk và overlay trước allocation/scan.
- Stats bytes phải tính bytes thực sự đã đọc/scan, không tính file bị filter trước.
- Timeout/cancel trả `CodeGrepError::Timeout` hoặc contract hiện hành; không trả partial success mà không đánh dấu `truncated`/error rõ ràng.

---

## 5. Output contract

Cập nhật response nhưng giữ backward compatibility cho Phase 1 fields:

```rust
pub struct GrepFileSummary {
    pub path: String,
    pub source: GrepSource,
    pub dirty: bool,
    pub match_count: Option<usize>,
    pub occurrence_count: Option<usize>,
}

pub struct GrepMatch {
    pub path: String,
    pub line: u64,
    pub column: usize,
    pub text: String,
    pub matched_substrings: Vec<String>,
    pub line_truncated: bool,
    pub context_before: Vec<String>,
    pub context_after: Vec<String>,
    pub source: GrepSource,
    pub dirty: bool,
    pub symbol_key: Option<String>,
}
```

Cần chốt trước code:

- `match_count` trong `Count` là số dòng;
- `occurrence_count` trong `CountMatches` là tổng occurrence;
- `FilesWithMatches`/`FilesWithoutMatch`/`Files` giữ `None` cho count nếu không scan/không yêu cầu;
- `total_matches` có semantics rõ cho từng mode, không tái sử dụng tên gây hiểu nhầm;
- binary/empty file output được ghi rõ trong docs và tests.

Nếu thay đổi field làm phá serde consumers Phase 1, dùng `Option`/`#[serde(default)]` hoặc versioned response field; không âm thầm đổi nghĩa field cũ.

---

## 6. Error contract và validation

Bổ sung error domain nếu cần:

```rust
InvalidFileType(String),
InvalidSort(String),
IncompatibleOptions(String),
TooManyPaths,
TooManyPatterns,
```

Rules:

- `pattern` + `patterns` cùng có: `IncompatibleOptions`.
- `path` + `paths` cùng có: `IncompatibleOptions`.
- `multiline_dotall` không có `multiline`: `IncompatibleOptions`.
- `only_matching` với `invert_match`: reject nếu semantics không xác định được, không tự chọn behavior mơ hồ.
- `Files` với bất kỳ pattern flag nào: reject hoặc bỏ qua theo contract; khuyến nghị reject rõ ràng.
- `before_context`/`after_context` chỉ validate bounds; summary modes reject non-zero context nếu muốn contract strict.
- Unknown type/sort/glob compile errors trả domain error ổn định.
- Không trả raw filesystem path ngoài project-relative representation.

---

## 7. Test plan

### 7.1. Regression Phase 1

Bắt buộc giữ nguyên và chạy lại:

- 16 `code_grep` unit tests.
- 2 `path_policy` unit tests.
- 4 `tests/code_grep.rs` production integration tests.
- Full all-target baseline: **333 passed / 0 failed / 1 ignored**.

### 7.2. Mode tests

- `FilesWithoutMatch`: file không match, file binary, file rỗng, file bị Deleted.
- `Count`: nhiều dòng match, nhiều match cùng dòng chỉ count 1 dòng.
- `CountMatches`: nhiều occurrence trên cùng dòng, overlap semantics, fixed strings.
- `Files`: không cần pattern, reject pattern/patterns và không đọc content.
- Mỗi mode với disk, Modified, Created, Deleted và `include_overlay=false`.

### 7.3. Pattern tests

- Multi-pattern OR, empty/too many patterns, pattern+patterns conflict.
- Fixed strings với regex metacharacters.
- Smart/sensitive/insensitive case.
- Word, line regexp, invert, only matching.
- Multiline với `multiline_dotall`, bounded large pattern, invalid combinations.
- LF/CRLF/no-final-newline.
- Counts và columns UTF-8 chính xác, không cắt giữa codepoint.

### 7.4. Filter tests

- `path`/`paths` conflict, multiple roots và overlap dedup.
- glob/iglob include/exclude, negation, invalid glob.
- file type/type-not, unknown type.
- max depth boundary 1/32, root file, nested directory.
- max filesize default, custom, hard cap 10 MiB, overlay equivalent.
- include hidden true/false; `.git`, `.env`, secret suffix vẫn bị deny.
- respect gitignore true/false; ignore symlink fail-closed.

### 7.5. Context/sort/stats/bounds

- before/after override context lines.
- Context merge/dedup quanh adjacent matches.
- path/modified/none và ascending/descending.
- stats bytes, disk/overlay counters và no secret path leak.
- limit/max_per_file exact-boundary và `truncated` true/false.
- timeout/cancel trong traversal, multiline và overlay-heavy request.
- deterministic output across repeated runs with same fixture.

### 7.6. Security and isolation

- Hai project không đọc chéo nhau qua paths/globs/overlay.
- Denied path không bị mở khóa bởi `include_hidden`, `respect_gitignore=false`, `glob`, `iglob`, `file_type` hoặc Created overlay.
- Symlink swap/no-follow và ignore file ngoài root vẫn fail-closed.
- No `CodeCache` dependency/import in code-grep module.
- Không lộ absolute root, secret bytes, DB credentials hoặc raw overlay checksums trong response/error.

### 7.7. Property/fuzz-style bounded tests

Nếu framework hiện có phù hợp, thêm test bounded cho:

- random path separators/`.`/backslash/control;
- random glob and pattern strings under max length;
- repeated/overlapping paths;
- UTF-8 boundary lines;
- large bounded pattern/file inputs.

Không đưa fuzz harness không bounded vào CI acceptance; mọi test phải có thời gian/memory cap.

---

## 8. Thứ tự triển khai đề xuất

### Revision 1A — Contract và normalize plan

1. Chốt `GrepMode`, request/response fields và serde defaults.
2. Tạo `GrepPlan`, validation và error mapping.
3. Giữ adapter-free domain API; cập nhật docs/comments.
4. Thêm compile-fail/contract tests cho option conflicts.

### Revision 1B — Modes và counting

1. Tách `FileScanResult` khỏi output mode.
2. Implement `FilesWithoutMatch`, `Count`, `CountMatches`.
3. Implement occurrence counting và binary semantics.
4. Regression unit/integration tests.

### Revision 1C — Pattern parity

1. Multi-pattern.
2. line regexp/invert/only matching.
3. multiline/multiline dotall/CRLF.
4. Context before/after independent.

### Revision 1D — Filters, sort, stats

1. paths/multi-root dedup.
2. iglob/type/type-not/max-depth/max-filesize.
3. include-hidden/respect-gitignore policy.
4. sort/sort-desc/stats.
5. Security, bounds và full regression.

Có thể gộp các revision nội bộ khi implementation nhỏ, nhưng không được bỏ các gate kiểm thử và evidence ở trên.

---

## 9. Validation và acceptance gate

### Targeted

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo clippy --lib --tests
cargo test --lib --no-fail-fast -- --test-threads=1
```

### Full

- Full all-target regression trên schema disposable mới, serial `--test-threads=1`.
- Giữ quyền database tối thiểu cho test HTTP nếu test suite cần.
- Không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn trong worker harness.
- Ghi pass/fail/ignored riêng, exit code và log path.
- Cleanup schema, root và process thuộc run.
- Baseline Phase 1 phải vẫn là **333 passed / 0 failed / 1 ignored** hoặc có sai lệch được giải thích rõ.

### Acceptance Phase 2

Chỉ đánh dấu Phase 2 `COMPLETED` khi:

1. Sáu mode và các option trong contract đã có test domain + production integration phù hợp.
2. Disk/overlay semantics nhất quán.
3. Security denylist, project isolation và bounds regression pass.
4. Phase 1 baseline không regression.
5. `cargo fmt`, `cargo check --all-targets`, targeted tests, clippy và full all-target run pass.
6. Không đăng ký MCP hoặc claim adapter support trước Phase 3.
7. Báo cáo Phase 2 ghi exact evidence, ignored tests và limitation còn lại.

---

## 10. File dự kiến thay đổi

### Production

- `src/modules/tools/code_grep.rs` — request/response, plan, modes, matcher, filters, sort/stats.
- `src/modules/files/search.rs` — multi-root/depth/filter policy primitives nếu cần.
- `src/modules/files/model.rs` — model search scope/filter nếu cần.
- `src/modules/files/error.rs` — error variants ổn định nếu cần.
- `src/modules/tools/mod.rs` — chỉ khi thêm module nội bộ; không MCP registration.

### Tests

- `src/modules/tools/code_grep.rs` — unit tests.
- `src/modules/files/path_policy.rs` — security regression nếu cần.
- `tests/code_grep.rs` — production-path integration.
- Có thể thêm test helper bounded riêng; không bypass FileService.

### Documentation

- `docs/code-grep/phase-2/report.md`.
- Cập nhật `docs/code-grep/report.md` sau acceptance.
- Không ghi credential/secret/absolute sensitive path vào log/report.

---

## 11. Ranh giới chuyển sang Phase 3

Phase 2 không được:

- thêm descriptor MCP `code_grep`;
- sửa `Session` để nhận tool mới;
- thay đổi `valid_arguments`/JSON schema runtime của MCP;
- thêm audit event hoặc HTTP/stdio adapter;
- populate `symbol_key` từ database.

Sau khi Phase 2 đạt acceptance, Phase 3 sẽ dùng domain contract đã ổn định để đăng ký MCP tool, bind trusted `Session.project_id`, validate JSON arguments và thêm symbol handoff mà không viết lại engine grep.
