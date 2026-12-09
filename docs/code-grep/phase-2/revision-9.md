# `code_grep` Phase 2 — Revision 9: Đóng Production Matrix và Quyết định Multiline

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-8.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — core walker/filter/sort/stats và full regression PASS; multiline parity và production matrix chi tiết còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không lặp lại

Revision 8 đã xác nhận:

- Candidate pipeline multi-scope resolve qua FileService.
- Dedup project-relative path trước sort/limit.
- Hidden/gitignore/depth policy áp dụng cho disk và overlay.
- `respect_gitignore=false` không tự mở ignore file.
- Occurrence scanner bounded, summary modes không tạo output thừa.
- Stats tính bytes thực sự scanner nhận và overlay files thực sự scan.
- Hard denylist và project isolation được giữ.
- Multiline API đã được kiểm tra; `grep-regex` có builder multi-line nhưng chưa đủ evidence để map span vào output/context bounded.
- Full all-target disposable regression: **338 passed / 0 failed / 1 ignored, exit 0**.

### Gap còn lại

1. Modified-time sort chưa có fixture matrix equal-mtime trên cả sáu mode.
2. Một số tổ hợp filter disk/overlay nâng cao chưa có integration fixture riêng cho type/depth/size/hidden/ignore.
3. Multiline vẫn trả `UnsupportedOption("multiline")`; full `rg` parity chưa được claim.
4. MCP/CLI/API và EditCache vẫn out of scope.

### Trạng thái chính xác

Phase 2 vẫn **PARTIAL**, dù full regression đã pass. Revision 9 phải đóng evidence matrix và quyết định contract multiline minh bạch. Không được đổi trạng thái `COMPLETED` bằng cách coi `UnsupportedOption` là parity đầy đủ nếu plan yêu cầu multiline bắt buộc.

---

## 2. Mục tiêu Revision 9

1. Tạo production fixture matrix cho modified-time sort trên cả sáu mode.
2. Tạo fixture matrix kết hợp filter trên disk và overlay.
3. Xác minh các counters/stats và `truncated` sau dedup/filter/sort.
4. Hoàn thiện multiline chỉ khi có mapping span → line/column/context bounded và test được; nếu không, chốt documented limitation.
5. Chạy lại targeted và full regression sau mọi thay đổi.
6. Append report Revision 9 theo workflow summary cũ → section mới → giữ lịch sử.

Không mở Phase 3 MCP/CLI/API, không triển khai EditCache production, không `code_read` overlay và không sửa CodeCache.

---

## 3. Invariants giữ nguyên

- FileService là boundary duy nhất cho path, metadata, content và ignore reads.
- Project isolation và trusted `project_id` ở mọi scope.
- No-follow, root confinement và hard denylist luôn thắng mọi filter.
- `EditOverlay > Disk`; Modified/Created/Deleted semantics không đổi.
- Candidate filters áp dụng nhất quán disk/overlay.
- `code_grep` không phụ thuộc CodeCache/index/graph DB.
- Output/resource/timeout/cancellation bounded.
- `truncated` chỉ true khi có dữ liệu bị bỏ hoặc hard bound/cancel cắt.
- Không leak absolute path, secret, credentials, overlay checksum hoặc raw sensitive metadata.

---

## 4. Modified-time sort integration matrix

### 4.1. Fixture

Trong `tests/code_grep.rs`, tạo project disposable với ít nhất ba file hợp lệ có nội dung match:

```text
src/a.rs
src/b.rs
src/c.rs
```

Thiết lập mtime có kiểm soát qua test-only helper/boundary phù hợp. Không dùng wall-clock hiện tại làm tie-break duy nhất. Nếu FileService chưa có metadata setter, thêm helper test-only trong đúng boundary hoặc dùng fixture API hiện hành; không ghi file trực tiếp để bypass policy.

Tạo thêm:

- một Modified overlay;
- một Created overlay;
- một Deleted overlay;
- duplicate/overlapping roots.

### 4.2. Cases

Chạy tất cả sáu mode:

```text
matches
files_with_matches
files_without_match
count
count_matches
files
```

Với mỗi mode, chạy:

```text
sort = path, modified, none
sort_desc = false, true
```

Assert:

- modified ASC/DESC đúng theo mtime;
- equal mtime tie-break bằng normalized path;
- Matches tie-break thêm line/column;
- overlay order theo policy deterministic đã document;
- Deleted không xuất hiện;
- duplicate root không tạo duplicate output;
- `limit` áp dụng sau sort;
- `stats.files_scanned`, `files_matched`, `overlay_files_scanned` không đổi sai do sort.

Nếu mtime không thể được lấy an toàn qua FileService, trả lỗi domain ổn định khi caller yêu cầu `modified`; không silently fallback sang path sort.

---

## 5. Filter matrix disk/overlay

Tạo fixture duy nhất dùng cho các mode và filter:

```text
src/lib.rs
src/main.rs
docs/readme.md
config/app.json
nested/deep/file.rs
.github/workflows/ci.yml
nested/.gitignore
nested/ignored.rs
nested/keep.rs
```

Overlay:

- Modified `src/lib.rs`;
- Created `src/generated.rs`;
- Created hidden `.config/tool.toml`;
- Created file trong ignored directory;
- Deleted `nested/keep.rs`.

### Cases bắt buộc

1. `include_hidden=false/true` trên root traversal.
2. Explicit hidden path hợp lệ và hard-denied hidden path.
3. `respect_gitignore=true/false`, nested ignore và negation.
4. `glob`/`iglob` include/exclude/negation.
5. `file_type` + `type_not`, unknown type.
6. `max_depth=1/2/32`.
7. Default/custom/hard-cap `max_filesize` trên disk và overlay.
8. Multi-root overlap với mọi filter.
9. Tất cả sáu mode và `include_overlay=true/false`.

Assert disk và overlay dùng cùng filter predicate; `Created` không lộ khi bị filter; `Deleted` luôn bị ẩn; denylist không bị mở khóa.

Nếu Created-only type classification chỉ hỗ trợ một tập type xác định từ path, phải ghi rõ type support trong domain error/docs và test đúng tập đó; không coi unknown Created type là match hợp lệ.

---

## 6. Multiline acceptance decision

### 6.1. Không được claim từ builder tồn tại

Việc `grep-regex` có API multi-line không đủ chứng minh domain hỗ trợ multiline. Cần evidence cho toàn bộ:

- bounded input;
- match span mapping;
- line/column 1-based;
- UTF-8/CRLF;
- context;
- `only_matching`/count semantics;
- disk và overlay;
- timeout/cancellation;
- max output/limit.

### 6.2. Nếu implement thật

- Tạo scanner riêng hoặc dùng API searcher đã kiểm chứng, không nối unbounded source.
- Giữ regex size/dfa limit, max filesize và 5s timeout.
- Document line/column là vị trí bắt đầu span.
- Document text/context cho cross-line span.
- Test cross-line, dotall, CRLF, no-final-newline, all relevant modes và overlay.
- Chạy full regression lại.

### 6.3. Nếu chưa implement an toàn

- Giữ `UnsupportedOption("multiline")`.
- Đổi docs/schema domain để mô tả đây là limitation có chủ ý, không phải `rg` parity hoàn toàn.
- Chỉ đánh dấu Phase 2 `COMPLETED` nếu product owner chấp nhận documented unsupported multiline trong acceptance contract; nếu không, giữ `PARTIAL` và ghi rõ blocker.
- Không đổi error thành success/empty response.

---

## 7. Output/stats/truncated verification

Sau filter + dedup + sort, kiểm tra:

- `Matches` output occurrence bounded;
- summary counts không bị output cap làm sai;
- `FilesWithoutMatch` và binary semantics consistent disk/overlay;
- `Count` đếm logical lines;
- `CountMatches` đếm occurrences;
- `Files` không đọc content;
- stats bytes không tính candidate bị filter trước scan;
- overlay counter chỉ tính Modified/Created thực sự scan;
- exact `limit`/`max_per_file` không false-positive `truncated`;
- item thứ `limit+1` chứng minh `truncated=true`.

---

## 8. Test và validation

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

- Full all-target trên schema disposable mới, serial `--test-threads=1`.
- Giữ `LOCK TABLES` tối thiểu nếu HTTP test cần.
- Không truyền `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Ghi pass/fail/ignored và exact exit code.
- Cleanup schema/root/process thuộc run.
- Không cộng standalone runs thành aggregate PASS.

### MCP evidence workflow

Sau mỗi code change:

```text
code_search -> code_read(symbol, checksum) -> targeted test -> report evidence
```

Trước khi cập nhật report:

1. Đọc report hiện tại.
2. Tóm tắt status, scope, evidence, failures, ignored, limitations và gaps.
3. So sánh evidence mới.
4. Viết section `Revision 9 — <date>`.
5. Append section, giữ toàn bộ lịch sử.

---

## 9. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Filter matrix disk/overlay và multi-root có production evidence đầy đủ.
2. Modified-time sort pass trên cả sáu mode, hai chiều và equal-mtime tie-break.
3. Stats, counts, occurrence, context và `truncated` không regression.
4. Multiline được implement an toàn hoặc limitation unsupported được product contract chấp nhận rõ ràng.
5. Security/project isolation/bounds/timeout/cancellation pass.
6. Phase 1 baseline pass.
7. Full all-target exit `0`, ignored tests tách riêng.
8. Report Revision 9 có summary report cũ trước evidence mới và không claim vượt source/test.

Nếu multiline là acceptance bắt buộc và vẫn unsupported, trạng thái phải là **PARTIAL**, dù mọi test khác pass.

---

## 10. Ranh giới Phase 3/4

Không làm trong Revision 9:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapter hoặc symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
