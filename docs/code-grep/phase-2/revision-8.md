# `code_grep` Phase 2 — Revision 8: Production Matrix, Multiline Gate và Full Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-7.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — core walker/filter/mtime sort đã triển khai; production matrix, multiline và full acceptance còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không triển khai lại

Revision 7 đã thêm production core cho:

- `SearchFilterPolicy` trong FileService walker: hidden, gitignore và max depth.
- `paths`/multi-root scope resolution qua FileService.
- Candidate path dedup theo project-relative identity.
- `iglob` case-insensitive với bounded glob compilation.
- `file_type`/`type_not` qua `ignore::types::TypesBuilder`.
- `max_filesize` cho disk metadata và overlay content trước scan.
- max depth trong walker.
- modified-time sort với path tie-break và `sort_desc`.
- Multiline vẫn fail-closed `UnsupportedOption` vì chưa có span-to-line mapping bounded an toàn.

Validation hiện có:

- 20 lib `code_grep` tests pass.
- 5 production integration tests pass.
- `cargo check --all-targets`, `cargo fmt --check`, `git diff --check` pass.
- Report đã được append theo workflow summary cũ → section mới → giữ lịch sử.

### Gap còn lại

1. Production matrix cho mọi tổ hợp filter trên disk và overlay chưa đủ.
2. `respect_gitignore=false`, hidden directories và Created overlay chưa có fixture integration riêng.
3. Type policy cho Created-only path còn giới hạn theo path classification.
4. Modified-time sort chưa có integration matrix cho equal mtime và cả sáu mode.
5. Multiline vẫn `UnsupportedOption` có chủ đích.
6. Full all-target acceptance chưa chạy sau Revision 7.

### Trạng thái chính xác

Phase 2 vẫn **PARTIAL**. Core implementation không đồng nghĩa acceptance hoàn tất. Revision 8 phải ưu tiên production evidence và quyết định multiline minh bạch; không đánh dấu `COMPLETED` nếu full parity/acceptance contract chưa đạt.

---

## 2. Mục tiêu Revision 8

1. Bổ sung production integration matrix cho filter behavior trên disk và overlay.
2. Khóa semantics `respect_gitignore=false` và `include_hidden` bằng fixture nested/hidden/Created.
3. Khóa type policy cho Created-only path bằng contract rõ ràng và tests.
4. Kiểm tra modified-time sort trên cả sáu mode, ascending/descending và equal-mtime tie-break.
5. Hoàn tất multiline nếu engine hỗ trợ bounded span mapping; nếu không, giữ unsupported contract và cập nhật acceptance limitation.
6. Chạy full all-target acceptance trên schema disposable mới.
7. Append report Revision 8 với evidence thực tế, không cộng các run riêng thành aggregate PASS.

Không mở Phase 3 MCP/CLI/API, không EditCache production, không `code_read` overlay và không sửa CodeCache.

---

## 3. Invariants phải giữ nguyên

- Mọi disk read, metadata read, type detection và ignore-file read đi qua FileService boundary.
- Mọi path được normalize, root-confined, no-follow và project-scoped.
- Hard denylist `.git`, `.env*`, private-key names và sensitive suffix thắng mọi filter.
- `EditOverlay > Disk`: Modified thay disk, Created bổ sung file, Deleted ẩn file.
- Disk và Created overlay chịu cùng glob/type/depth/size/hidden/ignore policy.
- `code_grep` không nhận/đọc/ghi `CodeCache`, index hoặc graph DB.
- Bounds, timeout, cancellation và deterministic sorting không được yếu đi.
- `truncated` chỉ true khi có item bị bỏ hoặc hard bound/cancellation cắt.
- Không leak absolute root, secret bytes, credentials, overlay checksum hoặc raw sensitive metadata.

---

## 4. Production integration matrix

Mở rộng `tests/code_grep.rs` qua async `code_grep::grep`, không chỉ test helper.

### 4.1. Multi-root và dedup

Fixture tối thiểu:

```text
src/lib.rs
src/nested/mod.rs
README.md
```

Cases:

- `paths = [".", "src"]` không duplicate.
- `paths = ["src", "src/lib.rs"]` không duplicate.
- `paths = ["src/lib.rs", "src\\lib.rs"]` normalize thành một candidate.
- Root file và root directory.
- Created-only file path chưa tồn tại disk.
- Deleted overlay dưới root chồng lấn vẫn bị ẩn hoàn toàn.

Assert candidate identity, output count, order và `truncated` sau dedup.

### 4.2. Glob/iglob/type

Fixture:

```text
src/lib.rs
src/main.RS
docs/readme.md
config/app.json
```

Cases:

- `glob = ["*.rs"]`.
- `iglob = ["**/*.rs"]` khớp case variants theo contract.
- Include + exclude + negation.
- `file_type = ["rust"]`.
- `type_not = ["json"]`.
- Include và type-not đồng thời.
- Unknown type trả `InvalidFileType` trước scan.
- Created overlay path được type-classify theo contract đã chọn; không yêu cầu disk metadata.

Nếu Created-only type classification không thể xác định đáng tin cậy từ path/type definitions, phải trả lỗi domain rõ ràng hoặc document loại file được hỗ trợ; không silently coi mọi Created file là match.

### 4.3. Hidden và gitignore

Fixture:

```text
.github/workflows/ci.yml
.config/tool.toml
build/generated.rs
nested/.gitignore
nested/ignored.rs
nested/keep.rs
```

Cases:

- `include_hidden=false`: hidden directories/files hợp lệ bị loại khi root traversal.
- `include_hidden=true`: `.github` và `.config` được thấy.
- Explicit hidden path giữ semantics Phase 1.
- `.git`/`.env`/secret suffix vẫn bị deny với mọi policy.
- `respect_gitignore=true`: ignored file/dir bị loại và nested negation giữ đúng behavior.
- `respect_gitignore=false`: ignored generated file được xét nhưng denylist/hidden/size/binary/bounds vẫn giữ.
- Created overlay trong ignored directory dưới cả hai policy.
- Ignore file symlink ngoài root fail-closed.

Assert disk and overlay have identical policy decisions.

### 4.4. Depth/size

- `max_depth=1`, `2`, `32` với nested directories.
- Root file không bị loại vì depth.
- Disk file đúng bằng, dưới và vượt max size.
- Modified/Created content đúng bằng, dưới và vượt max size.
- `Files` không đọc content để quyết định size.
- Stats không đếm bytes của candidate bị filter trước scan.

---

## 5. Modified-time sort matrix

### 5.1. Fixture và metadata

Tạo ít nhất ba disk files có mtime khác nhau qua test helper được kiểm soát; không dùng thời gian hiện tại làm tie-break duy nhất. Overlay Modified/Created phải có rule deterministic đã document.

### 5.2. Cases bắt buộc

Chạy qua tất cả sáu mode:

```text
sort = path, modified, none
sort_desc = false, true
```

Kiểm tra:

- modified ascending/descending;
- equal mtime → path tie-break;
- Matches → `(path, line, column)` tie-break sau file sort;
- overlay/disk ordering;
- multi-root duplicate candidate không ảnh hưởng sort;
- apply `limit` sau sort, không trước.

Nếu metadata mtime không thể lấy ổn định qua FileService, trả error rõ khi caller yêu cầu `modified`; không silently fallback sang path.

---

## 6. Multiline decision gate

### 6.1. Kiểm tra khả năng thật

Trước khi mở option:

1. Xác nhận version/API `grep-regex` và `grep-searcher` trong `Cargo.lock`.
2. Chứng minh match span có thể map bounded về line/column/context.
3. Kiểm thử single-line, cross-line, dotall, CRLF và no-final-newline.
4. Kiểm thử max filesize, regex size/dfa limit, timeout và cancellation.

### 6.2. Nếu implement được an toàn

- Bật multiline/dotall chỉ theo request.
- Giữ max file size, regex memory limits và timeout.
- Document line/column là vị trí bắt đầu match.
- Document text window/context và count semantics.
- Test disk, Modified, Created, Deleted, all applicable modes và limit.

### 6.3. Nếu không implement được

- Giữ `UnsupportedOption("multiline")`.
- Không nối file lớn vào String unbounded.
- Report rõ đây là limitation thực tế, không gọi là full `rg` parity.
- Phase 2 chỉ có thể `COMPLETED` nếu project contract chính thức cho phép documented unsupported; nếu full parity bắt buộc, giữ `PARTIAL` và mở revision tiếp theo.

---

## 7. Test matrix bổ sung

### Unit tests

- Multi-root path normalization/overlap dedup.
- Created-only candidate filtering.
- Glob/iglob/type/type-not.
- Hidden/ignore policy.
- Depth/size boundaries.
- Modified-time sort/tie-break.
- Stats with filtered candidates.
- Multiline success hoặc stable UnsupportedOption.
- All six modes, sort directions và exact truncated semantics.

### Production integration tests

- Multi-root and overlap.
- Disk + Modified/Created/Deleted under all relevant filters.
- Hidden/gitignore true/false.
- Created-only type/depth/size classification.
- All six modes with path/modified/none sorting.
- Stats response and no sensitive metadata.
- Project isolation through paths/globs/overlay.

### Regression

- Giữ 20 lib tests và 5 integration tests hiện có.
- Chạy lại Phase 1 security, symlink, overlay, timeout/cancellation tests.
- Xác nhận không có CodeCache reference trong code-grep domain.

---

## 8. Validation và report workflow

Trước khi viết report:

1. Đọc `docs/code-grep/phase-2/report.md` hiện tại.
2. Tóm tắt status, implemented scope, evidence, failures, ignored tests, limitations và remaining gaps.
3. So sánh evidence mới với summary; không ghi phần cũ như thay đổi mới.
4. Viết section `Revision 8 — <date>` chỉ gồm thay đổi/evidence mới.
5. Append section vào report và giữ nguyên toàn bộ lịch sử.
6. Tách unit, integration, full-suite, ignored và blocked evidence.
7. Không claim `COMPLETED` từ targeted/integration PASS nếu full acceptance hoặc multiline acceptance còn thiếu.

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
- Không để `FORGERUST_CONFIG_FILE` ngoài ý muốn vào worker harness.
- Ghi exact pass/fail/ignored và exit code.
- Cleanup schema/root/process chỉ thuộc run.
- Không cộng standalone runs thành aggregate PASS.

---

## 9. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Production matrix chứng minh multi-root/dedup, iglob, type, depth, size, hidden và gitignore policy trên disk và overlay.
2. Modified-time sort có evidence trên cả sáu mode và tie-break deterministic.
3. Existing path sort/stats/occurrence/count/context semantics không regression.
4. Multiline implement an toàn hoặc documented unsupported contract được project chấp nhận rõ; không claim vượt evidence.
5. Sáu mode có unit và production integration coverage.
6. Security, project isolation, bounds, timeout/cancellation pass.
7. Phase 1 baseline pass.
8. Full all-target exit `0`, ignored tests báo cáo riêng.
9. `report.md` có summary report cũ trước section mới và exact Revision 8 evidence.

---

## 10. Ranh giới Phase 3/4

Không làm trong Revision 8:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapter hoặc symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
