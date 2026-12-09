# `code_grep` Phase 2 — Revision 12: Chốt Mtime Matrix, Filter Coverage và Acceptance Contract

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-11.md`, `docs/code-grep/plan.md`  
> Trạng thái hiện tại: **PARTIAL — hidden/gitignore/overlay matrix và full regression PASS; equal-mtime, filter combinations và multiline parity còn mở**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không triển khai lại

Revision 11 xác nhận:

- Sáu mode grep và pattern/occurrence semantics.
- Multi-root scope, overlapping-path dedup, overlay precedence và Deleted suppression.
- Production filter matrix cho nested `.gitignore`, ignored disk/Created candidate và hidden `.github` directory.
- `include_hidden=true` cho hidden hợp lệ; hard denylist vẫn thắng mọi policy.
- `respect_gitignore=true/false` với disk và Created overlay.
- Depth/size bounds, stats, deterministic candidate pipeline và path/modified sort core.
- Multiline vẫn fail-closed bằng `UnsupportedOption("multiline")` vì chưa chứng minh span mapping bounded.
- Full disposable-schema regression: **340 passed / 0 failed / 1 ignored, exit 0**.
- MCP/CLI/API, EditCache, `code_read` overlay và CodeCache vẫn ngoài Phase 2.

### Gap thực tế còn lại

1. Chưa có helper mtime platform-stable và integration matrix equal-mtime trên cả sáu mode.
2. Type/depth/size chưa có coverage đầy đủ cho mọi Created-only type và các interaction chính.
3. Multiline vẫn unsupported; chưa thể claim full `rg` parity.

Revision 12 phải chỉ xử lý các gap trên, không lặp lại implementation đã được report là pass và không mở Phase 3/4.

---

## 2. Mục tiêu Revision 12

1. Tạo fixture/helper mtime deterministic, không phụ thuộc wall-clock hoặc filesystem ordering.
2. Chạy modified-time sort trên cả sáu mode, hai chiều, equal-mtime tie-break và limit-after-sort.
3. Hoàn tất integration coverage đại diện cho type, type-not, depth, filesize và Created-only overlay.
4. Xác minh các filter interaction không làm sai stats, counts, dedup, overlay precedence hoặc `truncated`.
5. Chốt multiline theo evidence: implement thật chỉ khi bounded span mapping đã chứng minh; nếu không, giữ unsupported contract và ghi rõ blocker/acceptance status.
6. Chạy targeted checks và full all-target regression.
7. Đọc report hiện tại, tóm tắt trước, rồi append section Revision 12 vào `report.md` với evidence chính xác.

---

## 3. Invariants bắt buộc giữ nguyên

- FileService là boundary cho path, metadata, content và ignore reads.
- Mọi path project-relative, normalized, root-confined, no-follow và project-scoped.
- Hard denylist `.git`, `.env*`, private-key names và sensitive suffix không bị bypass bởi hidden, glob, type, ignore hoặc overlay.
- `EditOverlay > Disk`: Modified thay disk, Created bổ sung, Deleted ẩn candidate.
- Disk và Created overlay chịu cùng glob/type/depth/size/hidden/ignore policy.
- `code_grep` không sử dụng CodeCache, code index hoặc graph database.
- Bounds, timeout, cancellation, deterministic ordering và output privacy không được yếu đi.
- `truncated=true` chỉ khi có item thực sự bị bỏ hoặc hard bound/cancellation cắt kết quả.

---

## 4. Mtime fixture và modified-time matrix

### 4.1. Helper deterministic

Trong `tests/code_grep.rs`, bổ sung test helper tại boundary phù hợp để tạo/đọc mtime ổn định:

- Dùng một mốc thời gian cố định hoặc relative ordering được kiểm soát.
- Không dùng `SystemTime::now()` làm tie-break.
- Không dựa vào thứ tự directory enumeration.
- Nếu platform không hỗ trợ set mtime ổn định qua boundary hiện tại, test phải fail rõ ở setup hoặc dùng abstraction test-only deterministic; không silently fallback sang path sort.
- Không leak absolute root, raw metadata không cần thiết hoặc checksum overlay trong response.

Tạo tối thiểu:

```text
src/old.rs
src/same-a.rs
src/same-b.rs
src/new.rs
```

Trong đó `same-a.rs` và `same-b.rs` có cùng mtime; các file còn lại có mtime nhỏ/lớn hơn theo fixture contract.

### 4.2. Sáu mode bắt buộc

Chạy từng fixture qua:

```text
Matches
FilesWithMatches
FilesWithoutMatch
Count
CountMatches
Files
```

Với mỗi mode, assert:

- `sort=modified`, ascending và descending.
- Equal mtime tie-break bằng normalized project-relative path.
- `Matches` giữ tie-break line rồi column khi cùng path.
- `sort=path` và `sort=none` không bị thay đổi ngoài contract hiện có.
- Overlay Modified/Created có ordering deterministic theo policy đã document.
- Deleted overlay không xuất hiện.
- Overlapping roots không làm thay đổi order hoặc count.
- Global `limit` áp dụng sau sort.
- `max_per_file` không làm sai file-level order hoặc summary counts.

Bổ sung ít nhất một test riêng cho exact-limit và one-extra-item để xác nhận `truncated` sau modified sort.

---

## 5. Filter và Created-only coverage

Không cần chạy Cartesian product vô hạn; cần ghi rõ các case đại diện và interaction được bao phủ.

### 5.1. Type/type-not

Fixture phải có tối thiểu:

```text
src/lib.rs
src/main.rs
docs/readme.md
config/app.json
config/tool.toml
```

Kiểm tra:

- `file_type` OR semantics.
- `type_not` loại sau include.
- include + type-not đồng thời.
- Unknown type trả lỗi validation ổn định trước scan.
- Created-only `.rs`, `.md`, `.json` và một extension không hỗ trợ được phân loại theo contract hiện hành.
- Created-only không được coi là match chỉ vì tồn tại; phải qua cùng predicate như disk.
- Type filter không mở hard-denied file.

Nếu type classification cho Created-only chỉ dựa trên path, ghi rõ giới hạn đó trong test/report; không thêm metadata giả hoặc đọc disk ngoài boundary.

### 5.2. Depth

Kiểm tra trên disk và overlay:

- `max_depth=1`, `2`, `32`.
- Root file không bị loại sai.
- Nested Created path tuân thủ depth của scope.
- Multi-root depth tính theo từng scope, sau đó dedup theo normalized project-relative path.
- Candidate bị loại bởi depth không góp `bytes_searched`, `files_matched` hoặc overlay scan counter.

### 5.3. Max filesize

Kiểm tra:

- file nhỏ, đúng boundary và vượt custom limit;
- Modified/Created content nhỏ, đúng boundary và vượt limit;
- default limit và hard cap;
- `Files` không materialize content chỉ để trả candidate metadata;
- file bị size filter trước scan không góp `bytes_searched`;
- oversize overlay không thay thế disk thành kết quả hợp lệ.

### 5.4. Interaction bắt buộc

Có ít nhất một production test cho mỗi nhóm:

1. type + type-not + Created overlay;
2. depth + overlapping roots + Deleted overlay;
3. filesize + Modified/Created overlay + stats;
4. hidden + gitignore + Created candidate;
5. glob/iglob + type + multi-root;
6. filter + modified sort + global limit;
7. filter + all six modes.

---

## 6. Stats, counts và output contract

Assert exact hoặc invariant rõ ràng cho các case matrix:

- `Count` đếm logical matching lines, không bị output cap ảnh hưởng.
- `CountMatches` đếm non-overlapping occurrences.
- `FilesWithMatches`/`FilesWithoutMatch` dùng file-level predicate.
- `Files` không scan content ngoài contract cần thiết.
- `files_scanned` và `files_matched` không đếm candidate bị filter trước scan.
- `bytes_searched` chỉ tính bytes thực sự scanner nhận.
- `overlay_files_scanned` chỉ tính Modified/Created thực sự scan.
- Exact `limit` không false-positive `truncated`.
- Item thứ `limit+1` chứng minh `truncated=true`.
- Multi-root dedup không nhân đôi stats.
- Không có absolute path, raw mtime, staged checksum hoặc secret trong stats/output.

---

## 7. Multiline decision gate

### Nếu đủ evidence để implement

Chỉ bật multiline sau khi chứng minh được bounded:

- input/memory và max filesize;
- regex/automaton limits;
- match span → 1-based line/column;
- UTF-8, CRLF và no-final-newline;
- context và `only_matching`;
- Count/CountMatches;
- disk/Modified/Created/Deleted overlay;
- timeout/cancellation;
- output limit và truncation.

Phải có tests cross-line, dotall và tất cả các mode bị ảnh hưởng.

### Nếu chưa đủ evidence

- Giữ `UnsupportedOption("multiline")`.
- Không nối unbounded file/repository vào một buffer để giả lập parity.
- Không đổi thành empty success hoặc silently ignore.
- Cập nhật report để phân biệt rõ: implementation limitation, acceptance blocker và out-of-scope.
- Nếu full `rg` parity yêu cầu multiline, Phase 2 vẫn **PARTIAL** dù matrix còn lại và full regression pass.
- Phase 3 adapter sau này phải giữ nguyên domain error, không tự bỏ qua option.

---

## 8. Validation bắt buộc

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

- Chạy full all-target trên disposable schema mới, serial `--test-threads=1`.
- Bảo đảm quyền test tối thiểu cần cho HTTP tests.
- Không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Báo cáo riêng pass/fail/ignored và exact exit code.
- Cleanup chỉ resource/schema/process do run tạo.
- Không cộng các standalone test run thành aggregate PASS.

Sau code change, giữ workflow:

```text
code_search -> code_read(path, symbol, expected_sha256)
-> targeted tests -> full regression -> report evidence
```

---

## 9. Report workflow bắt buộc

Trước khi cập nhật `docs/code-grep/phase-2/report.md`:

1. Đọc report hiện tại, bao gồm Revision 11.
2. Tóm tắt status, implementation, validation, ignored/blocked evidence, limitation và remaining gaps.
3. So sánh evidence Revision 12 với summary; không chép việc cũ thành implemented mới.
4. Viết section `Revision 12 — 2026-12-09`.
5. Append section, giữ toàn bộ Revision 1–11.
6. Tách unit, production integration, full-suite, ignored và blocked evidence.
7. Không đánh dấu `COMPLETED` nếu mtime matrix, filter evidence hoặc acceptance contract chưa đủ.

---

## 10. Definition of Done

Phase 2 chỉ được đánh dấu **COMPLETED** khi:

1. Modified-time sort pass trên cả sáu mode, asc/desc, equal-mtime tie-break và limit-after-sort.
2. Type/type-not, depth, filesize và Created-only classification có production evidence theo contract.
3. Hidden/gitignore/overlay matrix hiện có không regression.
4. Stats, count, occurrence, context, dedup và `truncated` đúng sau filter/sort/limit.
5. Security, project isolation, bounds, timeout và cancellation pass.
6. Multiline được implement bounded an toàn hoặc documented unsupported contract được acceptance owner chấp nhận rõ ràng.
7. Phase 1 baseline và full all-target exit `0`; ignored tests báo cáo riêng.
8. Report Revision 12 có summary report cũ trước evidence mới và không claim vượt source/test.

Nếu multiline vẫn là acceptance bắt buộc nhưng unsupported, trạng thái phải giữ **PARTIAL**.

---

## 11. Ranh giới Phase 3/4

Không làm trong Revision 12:

- MCP descriptor/registration hoặc ToolRegistry/Session wiring.
- CLI/HTTP/API adapter và schema runtime.
- EditCache/EditWorkspace production integration.
- `code_read` overlay support.
- Bất kỳ thay đổi nào đưa staged content vào `CodeCache`.
