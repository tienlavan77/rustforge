# `code_grep` Phase 2 — Revision 4: Hoàn thiện Traversal, Filters và Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-3.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — occurrence semantics PASS; traversal/filter, multiline, sort/stats và full acceptance còn thiếu**

---

## 1. Kết luận sau Revision 3

### Đã hoàn thành — không làm lại

- Sáu mode: `Matches`, `FilesWithMatches`, `FilesWithoutMatch`, `Count`, `CountMatches`, `Files`.
- Multi-pattern OR bounded, fixed-string escaping.
- `line_regexp`, `invert_match`, CRLF contract và independent context.
- `only_matching` trả toàn bộ occurrence non-overlapping trong một dòng, bounded bởi `max_per_file` và global `limit`.
- `Count` đếm logical matching lines; `CountMatches` đếm occurrences.
- Zero-width guard, output occurrence riêng và context không nhân bản sai.
- FileService boundary, project isolation, denylist, overlay precedence, timeout/cancellation và CodeCache isolation.
- Validation Revision 3: 18 lib `code_grep` tests, 4 production integration tests, `cargo check --all-targets`, fmt và diff check PASS.

### Gap còn lại theo `report.md`

1. `paths`/multi-root và overlap dedup chưa nối vào FileService walker.
2. `iglob` chưa hoạt động đầy đủ.
3. `file_type`/`type_not` chưa hoạt động đầy đủ.
4. `max_depth`/`max_filesize` chưa áp dụng đầy đủ.
5. `include_hidden`/`respect_gitignore` chưa configurable trong traversal.
6. Multiline matching thực tế vẫn bị reject có chủ đích.
7. Sort/sort-desc/stats chưa triển khai.
8. Chưa chạy full all-target acceptance sau Revision 3.

Revision 4 chỉ xử lý các gap này. Không triển khai MCP/CLI/API và không triển khai EditCache production.

---

## 2. Invariants phải giữ nguyên

- Mọi disk read, metadata và ignore-file read đi qua FileService boundary.
- `project_id` đến từ trusted context; không nhận root/project override từ request.
- Không follow symlink; giữ canonical root confinement, `O_NOFOLLOW` và kiểm tra handle.
- Denylist `.git`, `.env*`, private-key names và sensitive suffixes là hard deny, không bị bypass bởi hidden/ignore/glob/type/overlay.
- `EditOverlay > Disk`: `Modified` thay disk, `Created` bổ sung file, `Deleted` ẩn file.
- Cùng filter áp dụng cho disk, Modified và Created overlay.
- `code_grep` không đọc/ghi `CodeCache`, index hoặc graph database.
- Pattern, path, file size, depth, result, output, timeout và memory phải bounded.
- Exact boundary không được đánh dấu `truncated` nếu không có item bị bỏ.
- Output sort mặc định phải deterministic; stats không được leak path tuyệt đối, secret hoặc checksum overlay.

---

## 3. Multi-root `paths` và overlap dedup

### 3.1. Resolve atomically trước traversal

Tạo bước plan trước `spawn_blocking`:

```text
path / paths
  -> reject path + paths conflict
  -> normalize mỗi path
  -> resolve từng path qua FileService
  -> validate toàn bộ scopes
  -> deduplicate roots
  -> snapshot overlay một lần
  -> traversal
```

Rules:

- Một path invalid, denied, traversal, symlink-outside hoặc không hợp lệ làm cả request fail; không trả partial success.
- Root file và root directory đều được hỗ trợ.
- Path Created-only chưa có trên disk chỉ hợp lệ nếu overlay có `StagedEntry::Created` tương ứng.
- Normalize `/` và `\` thống nhất trước dedup.
- Dedup normalized project-relative roots trước traversal.

### 3.2. Dedup candidate

- Các roots chồng lấn như `. + src`, `src + src/lib.rs` không được trả một file hai lần.
- Dedup theo normalized project-relative file path sau walker và trước sort/limit.
- Overlay entry chỉ scan một lần dù được bao phủ bởi nhiều roots.
- `Deleted` entry phải loại file khỏi virtual candidate set trong mọi root.
- Thêm production integration tests cho duplicate roots, overlapping roots, root file và Created-only path.

---

## 4. `iglob` và file filter traversal

### 4.1. Glob/iglob

- Compile `glob` và `iglob` một lần trong immutable `GrepPlan`.
- `iglob` chỉ thay đổi case sensitivity của path glob; không thay đổi `case_mode` của regex.
- Include/exclude và negation phải giữ thứ tự deterministic.
- Glob compile error trả `InvalidGlob`, không âm thầm bỏ filter.
- Cùng quyết định glob áp dụng cho disk, Modified và Created.
- Security denylist chạy độc lập trước glob decision; glob `.env`/`.git/**` không mở khóa path.

Test bắt buộc:

- `*.rs`, `**/*.RS` với iglob;
- include + exclude;
- negation ordering;
- invalid glob;
- glob root-relative trong multi-root;
- denylist dù glob explicit.

### 4.2. File type/type-not

Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc helper được kiểm chứng; không tự tạo extension map không đầy đủ.

Semantics:

- `file_type`: OR giữa các type.
- `type_not`: loại trừ sau include.
- Chỉ `type_not`: áp dụng exclusion trên candidate set.
- Unknown type trả `InvalidFileType` trước traversal.
- `Files` lọc metadata/type mà không mở content.
- Created overlay phải được phân loại theo normalized path/type contract; không dựa vào metadata disk không tồn tại.

Test `rust`, `md`, `json`, unknown type, include + type-not, disk và Created overlay.

### 4.3. `max_depth`

- Dùng `WalkBuilder::max_depth` hoặc filter depth chính thức.
- Depth tính từ từng root; root file không bị loại nhầm.
- Validate bounds 1..=32; zero/over-cap trả `InvalidRequest`.
- Multi-root mỗi root bắt đầu depth riêng; output vẫn dedup theo project-relative path.
- Test depth 1, 2, 32, nested directory, root file và Created path.

### 4.4. `max_filesize`

- Default 2 MiB; hard cap 10 MiB.
- Reject zero và giá trị vượt hard cap.
- Disk metadata phải được kiểm tra trước allocation/read.
- Modified/Created kiểm tra `content.len()` trước scanner.
- `Files` dùng metadata/overlay length, không đọc content.
- Content modes bỏ candidate quá cỡ; stats không tính bytes chưa scan.
- Test default, custom, hard cap, binary và overlay.

### 4.5. Hidden và gitignore policy

`include_hidden`:

- `false`: hidden file/directory hợp lệ bị loại trong traversal.
- `true`: cho phép `.github`, `.config` và hidden hợp lệ.
- `.git`, `.env*`, private keys và sensitive suffixes vẫn hard deny.
- Explicit hidden path giữ semantics Phase 1 nếu không denied.
- Created overlay chịu cùng policy.

`respect_gitignore`:

- `true` mặc định: giữ `.gitignore`/`.ignore` behavior và FileService-confined reads.
- `false`: bỏ ignore filtering tùy chọn nhưng không bỏ path confinement, hidden policy, denylist, size, binary, limit hoặc timeout.
- Ignore cache phải phân biệt policy; không reuse decision của `true` cho `false`.
- Ignore symlink ngoài root vẫn fail-closed; `false` không cho thư viện tự mở ignore file.

Test nested ignore, negation, ignored directory, hidden, explicit hidden path và Created overlay dưới cả hai policy.

---

## 5. Multiline: triển khai an toàn hoặc contract limitation rõ ràng

### 5.1. Kiểm tra engine trước khi code

Trước implementation:

1. Kiểm tra API/version thực tế của `grep-regex` và `grep-searcher` trong `Cargo.lock`.
2. Xác định matcher/searcher có hỗ trợ multiline span và mapping line/column hay không.
3. Tạo fixture bounded cho single-line, cross-line, dotall, CRLF và no-final-newline.
4. Xác định cancellation checkpoint khi matcher xử lý block multiline.

Không nối toàn bộ file/repository vào String không bounded để giả lập multiline.

### 5.2. Nếu engine hỗ trợ đúng semantics

- Bật multiline chỉ khi `request.multiline=true`.
- `multiline_dotall` chỉ hợp lệ cùng multiline.
- Giữ regex size/dfa limits, max filesize và timeout 5 giây.
- Match xuyên dòng:
  - `line` là dòng bắt đầu match;
  - `column` là vị trí bắt đầu;
  - `text` là bounded match window;
  - context dựa trên logical line contract đã chốt.
- `Count` và `CountMatches` phải có semantics riêng, được document/test rõ.
- Test pathological regex, large bounded file, cancellation và overlay.

### 5.3. Nếu engine không hỗ trợ an toàn

Không giả lập unbounded. Trả error ổn định như `UnsupportedOption("multiline")`, cập nhật schema/domain docs và ghi limitation trong report.

Phase 2 chỉ được đánh dấu `COMPLETED` nếu:

- multiline đã implement an toàn; hoặc
- project chấp nhận documented unsupported option trong contract chính thức.

Nếu full `rg` parity là acceptance bắt buộc, giữ Phase 2 `PARTIAL` và mở revision tiếp theo; không claim parity khi request chỉ có field/validation.

---

## 6. Sort và stats

### 6.1. Sort

Tạo sort key ổn định trước `limit`:

- `path`: path ASC, default; Matches tie-break `(path, line, column)`.
- `modified`: mtime disk qua boundary; overlay dùng rule deterministic, không dùng current time mỗi callback.
- `none`: giữ traversal order và ghi rõ không deterministic giữa filesystem.
- `sort_desc`: đảo sau tie-break.
- Apply `limit` sau sort.

Tests:

- path asc/desc;
- modified asc/desc;
- equal mtime tie-break;
- duplicate roots;
- disk vs overlay ordering;
- all six modes.

### 6.2. Stats

Khi `stats=true`, trả bounded block:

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

- `bytes_searched` chỉ tính bytes thực sự đưa vào scanner.
- `overlay_files_scanned` chỉ đếm Modified/Created thực sự scan; Deleted không tính.
- `files_matched` theo semantics mode đã document.
- `elapsed_ms` telemetry, không assert exact value.
- Không expose absolute paths, raw mtime, overlay checksum hoặc secret.
- Không giữ per-file telemetry không bounded.

---

## 7. Chuẩn hóa response và `truncated`

Giữ semantics đã pass ở Revision 3:

- `Matches`: output mọi occurrence bounded theo `max_per_file`/`limit`.
- `Count`: số logical matching lines.
- `CountMatches`: số occurrence.
- `FilesWithMatches`/`FilesWithoutMatch`: file-level predicate.
- `Files`: candidate metadata, không đọc content.

`truncated=true` chỉ khi:

- có occurrence/file vượt global limit;
- có match vượt `max_per_file`;
- timeout/cancel hoặc hard resource bound cắt scan theo contract.

Nếu exact boundary không có item tiếp theo, giữ `truncated=false`. Thêm test cho từng mode và filter.

---

## 8. Test matrix Revision 4

### Unit tests

- paths normalize, invalid atomics, overlap dedup;
- glob/iglob include/exclude/negation/invalid;
- type/type-not/unknown type;
- depth boundaries;
- filesize default/custom/hard cap;
- hidden/ignore policy combinations;
- sort/sort-desc tie-break;
- stats counters and bounded output;
- multiline supported path hoặc stable unsupported error;
- exact limit/max-per-file/truncated.

### Production integration (`tests/code_grep.rs`)

- multi-root và overlapping roots;
- iglob, type/type-not, depth/size;
- hidden và `respect_gitignore` true/false;
- disk + Modified/Created/Deleted overlay dưới filter;
- all six modes;
- sort/stats;
- multiline success hoặc documented unsupported error;
- project isolation qua paths/globs/overlay.

### Regression

- Giữ toàn bộ 18 lib tests và 4 integration tests hiện có.
- Chạy lại denylist, symlink, overlay, timeout/cancellation và occurrence tests.
- Xác nhận không có `CodeCache` dependency/reference từ code-grep domain.

---

## 9. Files dự kiến thay đổi

- `src/modules/tools/code_grep.rs`: GrepPlan, multi-root plan, filters, sort/stats, multiline/unsupported error.
- `src/modules/files/search.rs`: walker depth/hidden/ignore/type/size primitives, vẫn giữ FileService boundary.
- `src/modules/files/model.rs`/`error.rs`: chỉ thêm model/error cần thiết.
- `tests/code_grep.rs`: production-path integration.
- Unit tests trong `src/modules/tools/code_grep.rs` và `src/modules/files/path_policy.rs` nếu cần.
- `docs/code-grep/phase-2/report.md`: evidence thực tế.

Không sửa `src/modules/mcp/server.rs`, `Session`, `ToolRegistry` hoặc EditCache implementation trong Revision 4.

---

## 10. Validation và acceptance gate

### Targeted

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

1. Chạy full all-target regression trên schema disposable mới, serial `--test-threads=1`.
2. Giữ quyền `LOCK TABLES` tối thiểu nếu HTTP test cần.
3. Không để `FORGERUST_CONFIG_FILE` ngoài ý muốn lọt vào worker harness.
4. Ghi pass/fail/ignored riêng, exact exit code và log path.
5. Cleanup schema/root/process chỉ thuộc run hiện tại.
6. Không suy diễn Phase 2 PASS từ targeted tests hoặc baseline Phase 1.

### Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Multi-root, overlap dedup, iglob, type/type-not, depth/size và hidden/ignore policy hoạt động trên disk và overlay.
2. `only_matching` và count semantics giữ nguyên sau filter/traversal.
3. Sort/sort-desc/stats có contract và test ổn định.
4. Multiline được implement an toàn hoặc documented unsupported contract được project chấp nhận rõ ràng.
5. Sáu mode có domain và production integration coverage.
6. Security denylist, project isolation, bounds, timeout/cancellation không regression.
7. Phase 1 regression vẫn pass.
8. Full all-target acceptance exit `0`, ignored tests được báo cáo riêng.
9. `docs/code-grep/phase-2/report.md` ghi exact evidence, không claim vượt source/test thực tế.

---

## 11. Ranh giới Phase 3

Không làm trong Revision 4:

- MCP descriptor/registration cho `code_grep`.
- `Session`/`ToolRegistry` wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapters.
- `include_symbols`/database symbol enrichment.
- EditCache/EditWorkspace production integration.

Sau khi Phase 2 đạt acceptance, Phase 3 mới đăng ký MCP tool trên domain contract đã ổn định.
