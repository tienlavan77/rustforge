# `code_grep` Phase 2 — Revision 2: Hoàn thiện `rg` Parity

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-1.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — core modes/pattern foundation PASS; pattern engine, traversal filters, output options và full acceptance còn thiếu**

---

## 1. Kết luận từ report Phase 2 / Revision 1

Các phần sau đã triển khai và không cần làm lại:

- `GrepMode::FilesWithoutMatch`, `Count`, `CountMatches`.
- `GrepRequest` fields nền tảng cho patterns, paths, iglob, hidden/ignore policy, depth/size bounds, independent context và pattern flags.
- `GrepFileSummary::occurrence_count`.
- Mutual exclusion và scalar validation cơ bản.
- Bounded OR multi-pattern; fixed-string multi-pattern escape an toàn.
- Phân biệt line match count và occurrence count; summary modes không bị sai do output cap.
- FileService boundary, project isolation, denylist, overlay precedence, timeout/cancellation và CodeCache isolation.
- Unit/integration hiện tại: 17 lib `code_grep` tests, 4 production integration tests; `cargo check --all-targets`, fmt và diff check PASS.

Các gap report xác nhận cần hoàn thiện:

1. `line_regexp`, `invert_match`, `only_matching`, multiline, dotall và CRLF mới có field/validation, chưa có output semantics đầy đủ.
2. `paths`/`iglob` chưa nối vào traversal multi-root và dedup.
3. `file_type`, `type_not`, `max_depth`, `max_filesize` chưa áp dụng đầy đủ vào walker/FileService.
4. `include_hidden` và `respect_gitignore` chưa thay đổi traversal policy.
5. Context before/after riêng, sort/sort-desc và stats chưa triển khai.
6. Chưa có full all-target acceptance cho Phase 2.

Revision 2 chỉ xử lý 6 gap trên. Không đăng ký MCP/CLI/API và không triển khai EditCache production.

---

## 2. Mục tiêu và thứ tự triển khai

Triển khai theo thứ tự để tránh output mode phụ thuộc vào traversal implementation:

```text
A. Chuẩn hóa GrepPlan + matcher semantics
   -> B. Một FileScanResult chung cho mọi mode
   -> C. Multi-root/filter traversal
   -> D. Context/sort/stats
   -> E. Unit + production integration + full acceptance
```

Mỗi bước phải giữ backward compatibility với 3 mode Phase 1 và 3 mode đã thêm ở Revision 1.

---

## 3. A — Hoàn thiện pattern engine

### 3.1. Tách match predicate khỏi output formatter

Không implement từng flag riêng trong từng mode. Tạo abstraction nội bộ tương tự:

```rust
struct CompiledPatterns {
    matcher: RegexMatcher,
    pattern_count: usize,
    line_regexp: bool,
    invert_match: bool,
    only_matching: bool,
    multiline: bool,
    crlf: bool,
}

struct FileScanResult {
    matched_lines: usize,
    occurrence_count: usize,
    matches: Vec<GrepMatch>,
    bytes_searched: u64,
    binary: bool,
}
```

Một file chỉ được scan một lần trong giới hạn request; `GrepMode` chỉ quyết định cách chuyển `FileScanResult` thành response.

### 3.2. `line_regexp`

- Semantics: pattern phải khớp toàn bộ logical line, tương đương anchor toàn dòng; không anchor sai khi file có CRLF hoặc dòng cuối không có newline.
- Với nhiều pattern, một dòng đạt nếu bất kỳ pattern nào khớp toàn dòng.
- `fixed_strings=true` vẫn phải escape literal trước khi thêm boundary/anchor.
- Cột match là cột bắt đầu logical line cho full-line match.
- Thêm tests: empty line, whitespace-only line, CRLF, no-final-newline, multi-pattern.

Không dùng string concatenation không bounded để bọc pattern; giới hạn tổng pattern vẫn phải được kiểm tra trước compile.

### 3.3. `invert_match`

- Predicate dòng là `!has_positive_match`.
- `FilesWithoutMatch` với `invert_match` phải định nghĩa rõ theo logical result: file có dòng thỏa predicate được xem là có match; không đảo file-level hai lần.
- `Count` đếm số dòng thỏa predicate.
- `CountMatches` với `invert_match` không đếm occurrence regex không tồn tại; đếm tối đa một inverted line theo semantics đã chốt, hoặc reject option nếu contract không thể biểu diễn rõ.
- `only_matching` + `invert_match` là combination mơ hồ; khuyến nghị trả `IncompatibleOptions`, không tự chọn behavior.
- Binary content vẫn bị skip theo policy Phase 1, không biến binary thành toàn bộ dòng inverted.

### 3.4. `only_matching`

- Trả từng occurrence match thay vì toàn bộ line; thêm field response ổn định như `matched_substrings` hoặc `match_text` theo contract hiện hành.
- Nhiều occurrence trên cùng logical line phải có column riêng và không vượt `max_per_file`/`limit`.
- `Count` vẫn đếm số dòng có match, không đếm số substring.
- `CountMatches` đếm occurrence non-overlapping theo semantics ripgrep/grep-matcher.
- Với `fixed_strings`, literal lặp lại trên một dòng phải trả đủ occurrence bounded.
- Context chỉ áp dụng cho logical match line; không nhân bản context cho từng occurrence.
- UTF-8 column và truncation phải giữ nguyên invariant Phase 1.

### 3.5. Multiline và dotall

- `multiline_dotall=true` chỉ hợp lệ khi `multiline=true`; conflict trả `IncompatibleOptions`.
- Dùng cấu hình matcher/searcher hỗ trợ multiline thay vì tự nối toàn bộ repository vào một String không bounded.
- Giới hạn input multiline ở `max_filesize`, regex size/dfa limit và timeout 5 giây.
- Khi match xuyên dòng, định nghĩa rõ:
  - line là dòng bắt đầu match;
  - column là byte/character column bắt đầu match;
  - text là bounded window chứa match;
  - context tính theo dòng bắt đầu hoặc toàn bộ range theo contract đã chọn.
- Không trả nội dung vượt `max_columns`; không cắt giữa UTF-8 codepoint.
- `Count` đếm logical match line theo dòng bắt đầu; `CountMatches` đếm occurrence bounded.
- Thêm cancellation checkpoint trong mỗi block multiline và test pattern pathological.

Nếu crate hiện tại không hỗ trợ đúng semantics multiline qua API đang dùng, không giả lập bằng regex không bounded. Có thể giới hạn option với `InvalidRequest` rõ ràng và ghi limitation, nhưng không claim full parity.

### 3.6. CRLF

- Tách logical line ending `\n` và optional `\r` theo `crlf`.
- Test cùng pattern trên LF, CRLF, file không newline cuối.
- `line_regexp`, columns, context và only-matching phải thống nhất giữa hai line ending.
- Không để `\r` lọt vào text trả về nếu contract coi CRLF là terminator.

---

## 4. B — Multi-root và filter traversal

### 4.1. `paths`

- Validate và resolve toàn bộ paths trước khi bắt đầu scan; một path invalid/denied làm request fail atomically.
- Resolve từng path qua `FileService::search_scope_at`/production boundary, không join path thủ công trong tool.
- Root file và root directory phải cùng được hỗ trợ.
- Normalize separators và dedup normalized roots.
- Nếu root overlap (`src` và `src/lib.rs`, hoặc `.` và `src`) thì một disk path chỉ xuất hiện một lần.
- Overlay entry cũng dedup theo normalized relative path, không phụ thuộc số root bao phủ entry.
- Sort sau dedup, trước apply `limit`, để kết quả deterministic.
- Nếu một path chưa tồn tại chỉ vì Created overlay, cho phép đúng khi overlay phù hợp; path disk không tồn tại và không có Created trả `FileNotFound` theo contract hiện hành.

### 4.2. `glob` và `iglob`

- Compile include/exclude patterns một lần trong `GrepPlan`.
- `iglob` phải case-insensitive nhưng không làm thay đổi case semantics của regex matcher.
- Pattern invalid trả `InvalidGlob`, không âm thầm bỏ filter.
- Áp dụng cùng filter cho disk và Created overlay.
- Security denylist chạy trước/độc lập với glob; glob `.env` hoặc `.git/**` không mở khóa path.
- Test negation ordering, root-relative matching, directory pruning và overlap nhiều roots.

### 4.3. `include_hidden`

- Mặc định `false`: loại hidden file/directory hợp lệ theo policy hiện tại.
- `true`: cho phép hidden hợp lệ như `.github/`, `.config/`, nhưng vẫn từ chối `.git`, `.env*` và secret suffixes.
- Explicit `path` vẫn giữ semantics Phase 1: path hợp lệ được truyền trực tiếp có thể được đọc dù hidden; denylist vẫn hard deny.
- Created overlay phải áp dụng cùng hidden policy, không được chỉ áp dụng cho disk walker.
- Thêm test hidden directory, hidden file, explicit hidden path và hidden denied path.

### 4.4. `respect_gitignore`

- Mặc định `true`: giữ `.gitignore`/`.ignore` behavior Phase 1 và FileService-constrained ignore reads.
- `false`: bỏ ignore filtering tùy chọn, nhưng vẫn giữ:
  - path confinement;
  - no-follow;
  - hard denylist;
  - hidden policy (trừ khi `include_hidden=true`);
  - max filesize, binary, limit, timeout.
- Không để `respect_gitignore=false` làm ignore file symlink được mở ngoài root.
- Cache ignore phải phân biệt execution policy; không dùng decision cache của `true` cho `false`.
- Test disk ignored file, ignored directory pruning, overlay Created ignored file với cả hai policy.

### 4.5. File type và depth/size

Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc abstraction tương đương, không tự duy trì danh sách extension thiếu kiểm chứng.

- `file_type`: include OR giữa các type.
- `type_not`: exclude sau include; nếu chỉ có type_not thì mọi type khác vẫn được xét.
- Unknown type trả `InvalidFileType` trước traversal.
- `max_depth`: depth tính từ từng root path, document rõ root file depth; bounds 1..32.
- `max_filesize`: default 2 MiB, hard max 10 MiB; reject zero/over-cap; áp dụng disk và overlay trước đọc/allocation.
- `Files` phải áp dụng type/depth/size metadata filter mà không đọc content.
- Summary/content modes phải dùng cùng candidate set; binary semantics không được làm Files và content modes nhầm lẫn.

---

## 5. C — Context, sort và stats

### 5.1. Independent context

- `context_lines` là default cho cả hai phía.
- `before_context`/`after_context` override từng phía, bounds 0..10.
- Chỉ `Matches` trả context; summary modes bỏ qua hoặc reject non-zero theo contract đã chốt, nhưng phải nhất quán.
- Match gần nhau phải merge/dedup context theo semantics rg-like; không trả cùng context line lặp không cần thiết.
- Context lines cũng `max_columns` truncate UTF-8 an toàn.
- Multiline context phải dùng logical line boundaries đã chốt ở phần pattern.

### 5.2. Sort

Tạo sort key nội bộ trước apply limit:

```rust
enum SortKey {
    Path(String),
    Modified(SystemTime),
    None(usize),
}
```

- `path` mặc định ASC deterministic.
- `modified` dùng mtime disk đã đọc qua boundary; overlay có policy deterministic riêng, không dùng thời điểm hiện tại mỗi callback.
- `none` giữ traversal order và phải ghi rõ không hứa deterministic giữa filesystem.
- `sort_desc` đảo sau khi tạo key; không đảo comparator từng mode theo cách gây khác nhau.
- Summary mode sort theo file; Matches sort `(path, line, column)` khi `sort=path`.
- Apply `limit` sau sort để `limit` deterministic.
- Test equal mtime/path tie-breakers.

### 5.3. Stats

Bổ sung response stats optional khi `stats=true`:

```rust
pub struct GrepStats {
    pub files_scanned: usize,
    pub files_matched: usize,
    pub bytes_searched: u64,
    pub overlay_files_scanned: usize,
    pub elapsed_ms: u64,
}
```

- `bytes_searched` chỉ tính bytes thực sự đưa vào scanner; file bị filter trước không tính.
- `overlay_files_scanned` chỉ đếm Modified/Created thực sự scan, không đếm Deleted.
- `files_scanned` và `files_matched` phải phân biệt summary/content mode rõ ràng.
- `elapsed_ms` telemetry, không dùng làm correctness assertion.
- Không expose absolute path, mtime raw nhạy cảm, checksum overlay hoặc secret content.
- Stats phải được tính bounded, không giữ toàn bộ per-file telemetry ngoài limit cần thiết.

---

## 6. D — Chuẩn hóa output mode

Tạo một bước `build_response(FileScanResult, GrepPlan)` để tránh mode drift:

- `Matches`: emit bounded `GrepMatch`, context/only-matching theo plan.
- `FilesWithMatches`: emit file nếu `matched_lines > 0`.
- `FilesWithoutMatch`: emit file nếu predicate không có match; document binary handling.
- `Count`: `match_count = matched_lines`, `occurrence_count = None`.
- `CountMatches`: `occurrence_count = occurrence_count`, `match_count = None` hoặc cả hai theo schema rõ ràng.
- `Files`: candidate metadata only, không content scanner.

Chốt và test các semantics khó:

1. Binary file trong `FilesWithoutMatch`: skip hay xem là no-match; chọn một behavior và giữ đồng nhất disk/overlay.
2. `invert_match` trong count modes.
3. `only_matching` với `max_per_file`.
4. Multiline match xuất hiện ở nhiều dòng.
5. `total_matches`, `files_matched`, `match_count`, `occurrence_count` không dùng lẫn nghĩa.

`truncated` chỉ true khi có item/candidate bị bỏ vì limit, max-per-file, timeout/cancel hoặc hard bound; exact-boundary không còn item phía sau phải giữ false như Phase 1.

---

## 7. Test matrix bắt buộc

### 7.1. Pattern semantics

- `line_regexp`: full line, empty line, whitespace, LF/CRLF/no-final-newline.
- `invert_match`: matches, files-with/without, count, count-matches.
- `only_matching`: one/multiple occurrence, UTF-8 column, max-per-file/limit.
- Multi-pattern OR + fixed strings + case mode + word.
- Multiline, dotall, bounded pathological regex and cancellation.
- Invalid combinations and invalid pattern errors.

### 7.2. Traversal/filter

- Single path vs multiple paths.
- Overlapping roots dedup.
- glob/iglob case and negation.
- Hidden true/false with explicit hidden path.
- Gitignore true/false, nested ignore and negation.
- file_type/type_not valid/unknown.
- max_depth boundaries.
- default/custom/hard-cap max_filesize.
- Disk and overlay Created/Modified/Deleted under every relevant filter.

### 7.3. Output

- Independent before/after context and adjacent-match merge.
- path/modified/none sort ascending/descending.
- Stats counters and no secret metadata.
- Counts unaffected by match output cap where contract requires full bounded file scan.
- Exact `limit`/`max_per_file` and one-extra probe.
- Repeated identical fixture gives identical path sort output.

### 7.4. Security/regression

- Project isolation across `paths`, glob and overlay.
- Denylist remains hard with hidden/ignore/glob/type options.
- Symlink and ignore-file confinement.
- No `CodeCache` reference/import from code-grep domain.
- Phase 1 unit/integration baseline unchanged.

Bổ sung production-path tests trong `tests/code_grep.rs` cho ít nhất:

- multi-root project request;
- `respect_gitignore` true/false;
- hidden and file-type filters;
- Created overlay under paths/glob/depth/size filters;
- new modes through async `grep()` entrypoint.

---

## 8. Thay đổi file dự kiến

### Production

- `src/modules/tools/code_grep.rs`: `GrepPlan`, compiled matcher, scan result, six modes, occurrence/only-matching/multiline, context, sorting, stats.
- `src/modules/files/search.rs`: multi-root candidate walking, hidden/ignore/depth/type/size filtering primitives; giữ FileService boundary.
- `src/modules/files/model.rs`: model search scope/filter nếu cần.
- `src/modules/files/error.rs`: `InvalidFileType`, option conflict hoặc domain variants nếu cần.

### Tests

- `src/modules/tools/code_grep.rs`: unit tests pattern/mode/output.
- `src/modules/files/path_policy.rs`: security regression nếu filter mới chạm path policy.
- `tests/code_grep.rs`: production async integration cho filters/modes/overlay.

### Documentation

- Cập nhật `docs/code-grep/phase-2/report.md` bằng evidence thực tế.
- Cập nhật `docs/code-grep/report.md` chỉ sau khi Phase 2 acceptance hoàn tất.
- Không ghi credential, secret, raw overlay content hoặc absolute sensitive roots.

---

## 9. Validation và acceptance gate

### Targeted validation

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo clippy --lib --tests
git diff --check
```

### Regression validation

- Chạy lại toàn bộ Phase 1 baseline: **333 passed / 0 failed / 1 ignored** trước khi claim Phase 2.
- Full all-target trên schema disposable mới, serial `--test-threads=1`.
- Giữ `LOCK TABLES` grant tối thiểu nếu full suite cần.
- Không truyền `FORGERUST_CONFIG_FILE` ngoài ý muốn cho worker harness.
- Ghi pass/fail/ignored riêng, exit code và log path.
- Cleanup schema, root và worker/daemon process thuộc run.

### Phase 2 Definition of Done

Chỉ đánh dấu `COMPLETED` khi:

1. Sáu mode có test engine và production async path.
2. Pattern flags đã có output semantics thực tế, không chỉ field/validation.
3. Multi-root, glob/iglob, type filters, depth/size, hidden/ignore policy hoạt động trên disk và overlay.
4. Context trước/sau, sort/sort-desc và stats có contract/test.
5. Security denylist, project isolation, bounds, timeout và cancellation không regression.
6. Phase 1 baseline và full all-target acceptance pass trong run sạch.
7. `cargo fmt`, check, clippy, targeted và full regression đạt.
8. `report.md` ghi exact evidence; test ignored được nêu riêng.
9. Không đăng ký MCP/CLI/API và không claim Phase 3 capability.

---

## 10. Ranh giới chuyển Phase 3

Không làm trong Revision 2:

- MCP descriptor/registration cho `code_grep`.
- `Session`/`ToolRegistry` wiring.
- JSON schema runtime hoặc `valid_arguments` mở rộng.
- CLI/HTTP adapter.
- `include_symbols`/database symbol enrichment.
- EditCache/EditWorkspace production implementation.

Sau khi Phase 2 đạt DoD, Phase 3 mới dùng domain contract đã ổn định để đăng ký MCP tool và bind trusted `Session.project_id`.
