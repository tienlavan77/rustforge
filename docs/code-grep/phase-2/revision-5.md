# `code_grep` Phase 2 — Revision 5: Production Traversal/Filter và Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-4.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — fail-closed contract đã hoàn tất; full `rg` parity chưa đạt**

---

## 1. Tóm tắt report hiện có trước khi chỉnh sửa

### Đã hoàn thành

- Sáu mode grep đã có.
- Multi-pattern, fixed-string, `line_regexp`, `invert_match`, `only_matching`, occurrence counting, zero-width guard và independent context đã có core semantics/test.
- Revision 4 đã thêm `UnsupportedOption` để các option chưa có implementation không bị silently ignored hoặc trả partial success.
- `multiline`, `paths`, multi-root, `iglob`, custom depth/size, hidden policy và `respect_gitignore=false` hiện fail-closed rõ ràng.
- Security invariants vẫn được giữ: FileService boundary, project isolation, hard denylist, overlay precedence, bounded timeout/cancellation và không chạm CodeCache.
- Validation gần nhất: 19 lib `code_grep` tests, 4 production integration tests, check all-targets, fmt và diff check đều PASS.

### Gap còn mở

- Multi-root `paths` và overlap dedup chưa nối vào FileService walker.
- `iglob`, file type/type-not, depth/size filtering, hidden policy và configurable gitignore chưa có production implementation.
- Multiline vẫn chưa bật vì engine hiện tại line-bounded; request trả `UnsupportedOption` có chủ đích.
- Sort/sort-desc/stats chưa triển khai.
- Full all-target acceptance chưa chạy lại sau Revision 4.
- MCP/CLI/API và EditCache vẫn out of scope của Phase 2.

### Trạng thái chính xác

Phase 2 hiện là **PARTIAL**. Revision 5 không được ghi nhận là đã hoàn tất chỉ vì fail-closed tests pass; cần implementation production và full acceptance evidence mới được claim `COMPLETED`.

---

## 2. Mục tiêu Revision 5

Triển khai các option traversal/filter/output còn thiếu trong domain core, thay thế các `UnsupportedOption` tương ứng bằng behavior thật:

1. `paths` và multi-root traversal với overlap dedup.
2. `iglob`.
3. `file_type` và `type_not`.
4. `max_depth` và `max_filesize`.
5. `include_hidden`.
6. `respect_gitignore` true/false.
7. `sort`, `sort_desc`.
8. `stats`.
9. Multiline: chỉ triển khai nếu API engine hiện tại cung cấp span-to-line mapping bounded/an toàn; nếu không, giữ `UnsupportedOption("multiline")` và ghi rõ limitation.
10. Full production integration và all-target acceptance.

Không mở Phase 3 MCP/CLI/API, không triển khai EditCache production và không sửa CodeCache.

---

## 3. Invariants không được thay đổi

- Mọi disk read, metadata và ignore file read đi qua FileService.
- Tất cả path đều project-relative, normalized, root-confined và không follow symlink.
- Denylist `.git`, `.env*`, private-key names và sensitive suffixes là hard deny, bất kể glob/iglob/hidden/ignore/type option.
- `EditOverlay > Disk`; Modified thay disk, Created bổ sung file, Deleted ẩn file.
- Disk và overlay Created phải chịu cùng filter semantics.
- `code_grep` không nhận, đọc hoặc ghi `CodeCache`.
- Tất cả pattern/path/file/result/depth/memory/timeout đều bounded.
- Không biến `UnsupportedOption` thành silently ignored.
- `truncated` chỉ true khi thực sự bỏ item hoặc bị hard bound/cancel cắt.
- Không trả absolute root, secret bytes, credentials hoặc overlay checksum trong response/error.

---

## 4. Thiết kế implementation

### 4.1. Tạo immutable `GrepPlan`

Không để walker tự đọc request raw. Chuẩn hóa một lần:

```text
GrepRequest
  -> validate scalar/conflicting options
  -> normalize path/paths
  -> resolve all SearchScopes through FileService
  -> compile glob/iglob/type filters
  -> configure hidden/ignore/depth/size policy
  -> compile matcher
  -> snapshot overlay once
  -> immutable GrepPlan
```

Nếu bất kỳ path/filter/pattern nào invalid, fail atomically trước scan.

`GrepPlan` phải chứa policy đã compile và được dùng giống nhau cho disk lẫn overlay.

### 4.2. Multi-root và dedup

- Resolve từng `paths` qua FileService; không tự `root.join(raw_path)` trong tool.
- `path` và `paths` loại trừ nhau.
- Normalize backslash/slash và dedup root scopes.
- Walker có thể trả nhiều lần cùng file do roots chồng lấn; dedup theo normalized project-relative path trước sort/limit.
- Overlay Created/Modified chỉ scan một lần dù nhiều roots cùng bao phủ.
- Một path invalid/denied/missing làm request fail theo contract hiện hành, trừ Created-only path hợp lệ trong overlay.
- Root file và root directory phải cùng hoạt động.

### 4.3. `iglob`

- Compile case-insensitive path glob một lần; không làm thay đổi case mode regex.
- Giữ include/exclude/negation ordering deterministic.
- Invalid glob trả `InvalidGlob`.
- Áp dụng cho disk, Modified và Created.
- Denylist kiểm tra độc lập trước glob.

### 4.4. File types

Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc abstraction tương đương đã kiểm chứng.

- `file_type`: OR giữa các type.
- `type_not`: exclusion sau include.
- Unknown type trả `InvalidFileType` trước traversal.
- `Files` lọc bằng path/type metadata, không đọc content.
- Created path không có disk metadata phải phân loại từ normalized path/type contract; không truy cập disk ngoài FileService.
- Test `rust`, `md`, `json`, include + type-not, unknown type và overlay Created.

### 4.5. Depth và filesize

- `max_depth` dùng walker depth chính thức từ từng root; bounds 1..=32.
- Root file không bị loại nhầm do depth.
- `max_filesize`: default 2 MiB, hard cap 10 MiB; reject zero/over-cap.
- Disk metadata được kiểm tra trước read/allocation.
- Modified/Created kiểm tra content length trước scan.
- `Files` không mở content để filter filesize.
- Stats không tính bytes của candidate bị size-filter.

### 4.6. Hidden và gitignore

`include_hidden`:

- `false`: loại hidden file/directory khi traversal.
- `true`: cho phép hidden hợp lệ như `.github`/`.config`.
- Explicit hidden path giữ semantics Phase 1.
- Hard denylist luôn thắng.

`respect_gitignore`:

- `true` mặc định: giữ `.gitignore`/`.ignore` và `SearchIgnoreCache`.
- `false`: bỏ ignore matching nhưng không bỏ confinement, denylist, hidden policy, size, binary, limit hoặc timeout.
- Cache phải phân biệt policy của execution.
- Không để `respect_gitignore=false` khiến thư viện tự mở ignore file ngoài boundary.
- Test nested ignore, negation, ignored dirs và Created overlay trong cả hai policy.

---

## 5. Sort và stats

### 5.1. Sort

Tạo sort key trước apply `limit`:

- `path`: path ASC, default; Matches tie-break `(path, line, column)`.
- `modified`: mtime disk qua boundary; overlay dùng tie-break deterministic, không dùng current time trong callback.
- `none`: traversal order, document rõ tính không deterministic.
- `sort_desc`: đảo sau tie-break.
- Tất cả sáu mode phải dùng cùng sort semantics theo loại output.

Test path/modified/none asc-desc, equal mtime, duplicate roots và disk/overlay.

### 5.2. Stats

Khi `stats=true`, trả bounded:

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
- `overlay_files_scanned` chỉ tính Modified/Created đã scan.
- `files_matched` phải được document theo từng mode.
- `elapsed_ms` telemetry, không assert exact value.
- Không giữ unbounded per-file telemetry.

---

## 6. Multiline decision gate

Trước khi sửa matcher:

1. Kiểm tra version/API thực tế của `grep-regex` và `grep-searcher` trong `Cargo.lock`.
2. Xác định có thể map span multiline về line/column/context bounded hay không.
3. Viết fixture bounded cho single-line, cross-line, dotall, CRLF và no-final-newline.
4. Kiểm tra timeout/cancellation trong multiline path.

Nếu API hỗ trợ an toàn:

- implement multiline với max filesize, regex size/dfa limit và timeout;
- line/column là vị trí bắt đầu match;
- output match window bounded;
- count semantics được test riêng;
- thêm disk/overlay tests.

Nếu API không hỗ trợ an toàn:

- giữ `UnsupportedOption("multiline")`;
- không tự nối file lớn vào String không bounded;
- report limitation rõ ràng;
- không claim full `rg` parity nếu plan yêu cầu multiline bắt buộc.

---

## 7. Response và `truncated`

Giữ semantics đã pass:

- `Matches`: occurrences bounded bởi `max_per_file`/global `limit`.
- `Count`: logical matching lines.
- `CountMatches`: occurrences.
- `FilesWithMatches`/`FilesWithoutMatch`: file predicate.
- `Files`: candidate metadata, không scan content.

`truncated=true` chỉ khi có item/candidate bị bỏ vì limit, max-per-file, timeout/cancel hoặc bound. Exact boundary không có item kế tiếp giữ `false`.

---

## 8. Test plan

### Unit

- paths normalization, invalid atomicity, overlapping-root dedup;
- glob/iglob include/exclude/negation/invalid;
- file type/type-not/unknown type;
- max depth boundaries;
- default/custom/hard-cap filesize;
- hidden and ignore policies;
- sort/sort-desc tie-break;
- stats counters;
- multiline supported path hoặc stable UnsupportedOption;
- exact limit/max-per-file/truncated.

### Production integration (`tests/code_grep.rs`)

- Multiple and overlapping roots.
- iglob/type/type-not/depth/size.
- Hidden and `respect_gitignore` true/false.
- Disk + Modified/Created/Deleted overlay under filters.
- All six modes.
- Sort/stats.
- Multiline success hoặc documented unsupported behavior.
- Project isolation qua multi-path/glob/overlay.

### Regression

- Giữ 19 lib tests và 4 integration tests hiện có.
- Chạy lại Phase 1 security/overlay/timeout tests.
- Xác nhận code-grep không import/reference CodeCache.

---

## 9. Validation và report workflow

Trước khi viết báo cáo, bắt buộc:

1. Đọc `docs/code-grep/phase-2/report.md` hiện tại.
2. Tóm tắt status, implemented scope, validation, failures, ignored tests, limitations và remaining gaps.
3. So sánh evidence mới với report cũ; không ghi lại phần cũ như phần mới.
4. Viết section `Revision 5 — <date>` chỉ chứa thay đổi/evidence mới.
5. Append section đó vào `report.md`, giữ nguyên lịch sử trước đó.
6. Không claim `COMPLETED` từ targeted tests nếu chưa có full acceptance cần thiết.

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
- Không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Ghi pass/fail/ignored và exact exit code.
- Cleanup schema/root/process thuộc run.
- Không cộng các lần chạy riêng thành aggregate PASS.

---

## 10. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Multi-root/dedup, iglob, type/type-not, depth/size, hidden/ignore policy hoạt động production trên disk và overlay.
2. Sort/sort-desc/stats có contract và tests ổn định.
3. `only_matching`/count semantics không regression sau traversal filters.
4. Multiline được implement an toàn hoặc documented unsupported contract được project chấp nhận rõ; nếu full parity bắt buộc thì phải implement thật.
5. Sáu mode có domain và production integration coverage.
6. Security, project isolation, bounds, timeout/cancellation pass.
7. Phase 1 regression vẫn pass.
8. Full all-target exit `0`, ignored tests báo cáo riêng.
9. `report.md` có summary report cũ trước section mới và exact evidence Revision 5.

---

## 11. Ranh giới Phase 3/4

Không làm trong Revision 5:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapters hoặc symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
