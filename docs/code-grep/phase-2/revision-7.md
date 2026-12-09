# `code_grep` Phase 2 — Revision 7: Hoàn thiện FileService Walker và Filter Parity

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-6.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — path sort/stats core đã PASS; traversal/filter production, multiline và full acceptance còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành và không làm lại

Các revision trước đã hoàn thiện:

- Sáu mode grep.
- Multi-pattern, fixed strings, `line_regexp`, `invert_match`.
- `only_matching` với occurrence non-overlapping bounded.
- `Count` theo logical lines, `CountMatches` theo occurrences.
- Zero-width guard và independent before/after context.
- Fail-closed `UnsupportedOption` cho capability chưa có implementation.
- FileService confinement, project isolation, hard denylist, overlay precedence, timeout/cancellation và CodeCache isolation.
- `SortMode` path ordering deterministic và `sort_desc` cho candidate set hiện có.
- `GrepStats` bounded với file/byte/overlay counters và elapsed telemetry.
- Validation Revision 6: **20 lib tests**, **5 production integration tests**, `cargo check --all-targets`, fmt và diff check PASS.

### Gap còn lại

Theo report Revision 6:

1. Multi-root traversal, overlap dedup và Created-only roots chưa nối vào FileService walker.
2. `iglob`, file type/type-not, depth/size filtering, hidden và configurable gitignore chưa có behavior thật; hiện fail-closed.
3. Modified-time sort chưa triển khai; hiện mới có path asc/desc.
4. Multiline vẫn `UnsupportedOption` vì chưa có span mapping bounded an toàn.
5. Full all-target acceptance chưa chạy lại sau Revision 6.

### Trạng thái chính xác

Phase 2 vẫn **PARTIAL**. Path sort/stats không đủ để claim full parity. Revision 7 phải có production walker/filter evidence; không biến `UnsupportedOption` thành silently ignored.

---

## 2. Mục tiêu Revision 7

1. Mở rộng FileService search primitives để hỗ trợ nhiều `SearchScope` trong một execution.
2. Implement multi-root paths và overlap dedup.
3. Implement `iglob`, file type/type-not, max depth, max filesize.
4. Implement hidden/ignore policy thật, vẫn giữ hard denylist.
5. Implement modified-time sort với tie-break deterministic.
6. Giữ multiline fail-closed nếu engine chưa hỗ trợ an toàn; chỉ mở khi có bằng chứng span mapping.
7. Bổ sung production integration tests và full acceptance.

Không mở Phase 3 MCP/CLI/API, không EditCache production, không `code_read` overlay và không sửa CodeCache.

---

## 3. Invariants không được thay đổi

- FileService là boundary duy nhất cho disk path resolution, metadata, content read và ignore-file read.
- `project_id` đến từ trusted context; mọi query/lookup vẫn project-scoped.
- Normalize + root confinement + no-follow + `O_NOFOLLOW`/handle recheck giữ nguyên.
- `.git`, `.env*`, private-key names và sensitive suffixes là hard deny, không filter nào bypass được.
- `EditOverlay > Disk`; Modified thay disk, Created bổ sung file, Deleted ẩn file.
- Disk và Created overlay dùng cùng filter pipeline.
- `code_grep` không nhận, đọc hoặc ghi `CodeCache`; không truy cập index/graph.
- Tất cả input/output/resource/time đều bounded và cancellation-aware.
- `truncated` chỉ true khi có dữ liệu thực sự bị bỏ hoặc execution bị hard bound/cancel cắt.

---

## 4. FileService multi-root walker

### 4.1. Plan trước traversal

Tạo immutable plan sau validation:

```text
GrepRequest
  -> validate conflicts/bounds
  -> normalize path/paths
  -> resolve every scope via FileService
  -> compile glob/iglob/type policies
  -> set hidden/ignore/depth/size policies
  -> compile matcher
  -> snapshot overlay once
  -> collect candidates
  -> dedup
  -> sort
  -> scan/build response
```

- `path` và `paths` loại trừ nhau.
- Resolve toàn bộ scope trước khi scan; invalid/denied/traversal/symlink-outside làm request fail atomically.
- Created-only path chưa tồn tại disk chỉ hợp lệ nếu overlay có Created phù hợp.
- Không join raw caller path với root trong `code_grep`.

### 4.2. API nội bộ nên bổ sung

Mở rộng `src/modules/files/search.rs`, không bypass boundary:

```rust
pub(crate) struct SearchFilterPolicy {
    pub include_hidden: bool,
    pub respect_gitignore: bool,
    pub max_depth: Option<usize>,
    pub max_filesize: u64,
    // compiled glob/type policy is owned by the execution plan
}

pub(crate) fn search_walk_scopes(
    scopes: &[SearchScope],
    policy: &SearchFilterPolicy,
    ...
) -> Result<SearchWalk, FileServiceError>;
```

Tên/API có thể điều chỉnh theo code hiện tại, nhưng phải đảm bảo:

- walker trả normalized project-relative path;
- metadata/ignore read vẫn qua FileService helpers;
- traversal errors không bị nuốt;
- symlinks không được follow;
- policy là per execution, không global mutable state.

### 4.3. Overlap dedup

Candidate identity là normalized project-relative path. Test:

```text
paths = [".", "src"]
paths = ["src", "src/lib.rs"]
paths = ["src/lib.rs", "src\\lib.rs"]
```

Expected:

- mỗi disk path đúng một lần;
- Modified/Created chỉ scan một lần;
- Deleted không xuất hiện ở root nào;
- dedup trước sort và global `limit`.

### 4.4. Created-only roots

- Path file chưa có disk nhưng có Created entry chính xác: scan được.
- Path directory synthetic chỉ cho phép nếu contract hỗ trợ Created children; lọc prefix/filter trước khi thêm.
- Không có Created phù hợp: trả `FileNotFound` theo contract.
- Không gọi metadata disk cho file synthetic ngoài boundary.

---

## 5. Implement filter behavior thật

### 5.1. `glob`/`iglob`

- Compile một lần trong plan.
- `iglob` case-insensitive chỉ cho path pattern.
- Include/exclude/negation ordering deterministic.
- Invalid pattern trả `InvalidGlob` trước traversal.
- Áp dụng giống nhau cho disk/Modified/Created.
- Hard denylist chạy độc lập trước glob.

Tests: include/exclude, negation, case variants, invalid glob, overlapping roots và denylist glob.

### 5.2. `file_type`/`type_not`

- Dùng `ignore::types::TypesBuilder::add_defaults()` hoặc helper tương đương.
- `file_type` là OR; `type_not` loại sau include.
- Unknown type trả `InvalidFileType` trước traversal.
- `Files` dùng path/type metadata, không đọc content.
- Created path phân loại từ path/type policy, không yêu cầu disk metadata.
- Tests Rust/Markdown/JSON, include + exclusion, unknown type và overlay.

### 5.3. `max_depth`

- Dùng depth chính thức của walker từ từng root.
- Validate 1..=32.
- Root file hợp lệ.
- Multi-root depth tính riêng, candidate output dedup theo project-relative path.
- Tests boundary 1/2/32, nested dir, root file, Created path.

### 5.4. `max_filesize`

- Default 2 MiB, hard cap 10 MiB.
- Reject zero/over-cap.
- Disk metadata check trước bounded read/allocation.
- Modified/Created content length check trước scan.
- `Files` không đọc content.
- Stats không tính bytes candidate bị filter.
- Tests default/custom/hard cap, binary và overlay.

### 5.5. Hidden/gitignore

`include_hidden`:

- false loại hidden trong traversal;
- true cho hidden hợp lệ;
- explicit hidden path giữ Phase 1 semantics;
- hard denylist luôn thắng.

`respect_gitignore`:

- true mặc định, dùng `.gitignore`/`.ignore` qua FileService và SearchIgnoreCache;
- false bỏ ignore matching nhưng giữ confinement, denylist, hidden, size, binary, bounds và timeout;
- cache phải phân biệt policy execution;
- ignore symlink ngoài root fail-closed.

Tests nested ignore/negation, hidden dirs/files, explicit hidden, ignored Created và cả hai policy.

---

## 6. Modified-time sort

Path sort/stats đã có, chỉ bổ sung modified sort:

- Lấy mtime qua FileService metadata boundary, không mở path trực tiếp từ tool.
- Overlay Modified/Created cần policy deterministic; không dùng `SystemTime::now()` mỗi callback.
- Tie-break bằng normalized path rồi line/column cho Matches.
- `sort_desc` đảo sau khi hoàn tất tie-break.
- Áp dụng sort trước global `limit`.
- Test equal mtime, missing/unstable mtime, disk vs overlay và cả sáu mode.

Nếu mtime không thể lấy an toàn qua boundary, trả error rõ ràng hoặc fallback contract đã document; không silently đổi sang path sort khi caller yêu cầu modified.

---

## 7. Multiline decision gate

Trước implementation:

1. Kiểm tra API/version thực tế trong `Cargo.lock`.
2. Chứng minh span multiline map được về line/column/context bounded.
3. Fixture single-line, cross-line, dotall, CRLF, no-final-newline.
4. Kiểm tra regex limits, max filesize, timeout và cancellation.

Nếu tất cả đạt:

- implement multiline/dotall;
- test disk/overlay, counts, context, limit và cancellation.

Nếu không đạt:

- giữ `UnsupportedOption("multiline")`;
- không nối file lớn vào String không bounded;
- ghi limitation chính xác trong report;
- không claim full `rg` parity.

---

## 8. Test plan

### Unit

- scope normalization/atomic errors/overlap dedup;
- glob/iglob;
- type/type-not/unknown;
- depth/filesize boundaries;
- hidden/gitignore policies;
- modified sort/tie-break;
- existing path sort/stats regression;
- multiline success hoặc stable unsupported error;
- exact limit/max-per-file/truncated.

### Production integration (`tests/code_grep.rs`)

- multiple/overlapping paths;
- Created-only scope;
- iglob/type/depth/size;
- hidden and gitignore true/false;
- disk + Modified/Created/Deleted under filters;
- all six modes;
- modified sort and stats;
- project isolation through paths/globs/overlay;
- multiline success hoặc documented UnsupportedOption.

### Regression

- Giữ 20 lib tests và 5 integration tests hiện tại.
- Chạy lại Phase 1 security/overlay/timeout tests.
- Xác nhận không có `CodeCache` dependency/reference trong code-grep.

---

## 9. Report workflow bắt buộc

Trước khi cập nhật `docs/code-grep/phase-2/report.md`:

1. Đọc report hiện tại.
2. Tóm tắt status, implemented scope, validation evidence, failures, ignored tests, limitations và gaps.
3. So sánh evidence mới với summary; không ghi phần cũ như thay đổi mới.
4. Viết section `Revision 7 — <date>` chỉ chứa thay đổi/evidence mới.
5. Append section vào report, giữ nguyên toàn bộ lịch sử.
6. Tách targeted, integration, full-suite và ignored evidence.
7. Chỉ ghi `COMPLETED` khi full acceptance contract của Phase 2 đạt; `UnsupportedOption` tests không tự chứng minh parity.

Targeted validation:

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --lib path_policy --no-fail-fast -- --nocapture
cargo clippy --lib --tests
git diff --check
```

Full acceptance:

- full all-target trên schema disposable mới, serial `--test-threads=1`;
- giữ quyền `LOCK TABLES` tối thiểu nếu HTTP test cần;
- không để `FORGERUST_CONFIG_FILE` ngoài ý muốn vào worker harness;
- ghi pass/fail/ignored và exact exit code;
- cleanup schema/root/process chỉ thuộc run;
- không cộng standalone runs thành aggregate PASS.

---

## 10. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Multi-root/dedup, iglob, type/type-not, depth/size, hidden/ignore policy có production behavior trên disk và overlay.
2. Modified-time sort có contract/test ổn định; path sort/stats không regression.
3. Existing occurrence/count/context semantics pass sau filters.
4. Multiline implement an toàn hoặc limitation được project chấp nhận rõ; nếu full parity bắt buộc thì phải implement thật.
5. Sáu mode có unit + production integration coverage.
6. Security, project isolation, bounds, timeout/cancellation pass.
7. Phase 1 baseline pass.
8. Full all-target exit `0`, ignored tests báo cáo riêng.
9. Report Revision 7 có summary report cũ trước section mới và exact evidence.

---

## 11. Ranh giới Phase 3/4

Không làm trong Revision 7:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapter, symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
