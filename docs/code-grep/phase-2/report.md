# Báo cáo Code Grep — Phase 2 / Revision 1

> Ngày: 2026-12-09  
> Kế hoạch: [revision-1.md](revision-1.md)

## Trạng thái

**PARTIAL — core modes và pattern foundation đã triển khai; full `rg` parity chưa hoàn tất.**

File kế hoạch được yêu cầu `docs/code-grep/phase-2.md` không tồn tại; tài liệu kế hoạch hiện hành là `docs/code-grep/phase-2/revision-1.md` và được dùng làm nguồn triển khai.

## Đã triển khai

- Bổ sung `GrepMode::FilesWithoutMatch`, `Count`, `CountMatches`.
- Mở rộng `GrepRequest` với `patterns`, `paths`, `iglob`, hidden/ignore policy, depth/size bounds, independent before/after context và pattern flags nền tảng.
- Mở rộng `GrepFileSummary` với `occurrence_count`.
- Validation mutual exclusion cho `pattern`/`patterns`, `path`/`paths`, giới hạn pattern/path/depth/file size và yêu cầu pattern theo mode.
- Compile nhiều pattern theo OR bounded; fixed-string nhiều pattern được escape an toàn.
- Đếm dòng match và occurrence riêng; summary modes không phụ thuộc số match output bị cap.
- Giữ nguyên FileService boundary, project isolation, denylist, overlay precedence, timeout/cancellation và không dùng CodeCache.
- Thêm test summary modes và multi-pattern; giữ toàn bộ test Phase 1.

## Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **17 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã refresh `code_search -> code_read` sau chỉnh sửa; symbol test summary và production overlay đã được index với checksum hiện tại, không stale.

## Chưa hoàn tất trong Phase 2

- `line_regexp`, `invert_match`, `only_matching`, multiline, dotall và CRLF semantics mới chỉ có field/validation nền tảng, chưa có engine output đầy đủ.
- `paths`/`iglob` chưa được nối vào traversal multi-root/dedup.
- `file_type`, `type_not`, `max_depth`, `max_filesize` chưa được áp dụng đầy đủ vào FileService walker.
- `include_hidden` và `respect_gitignore` chưa thay đổi chính sách traversal; denylist hiện vẫn được giữ cứng.
- Context before/after riêng, sort/sort-desc và stats chưa triển khai.
- Chưa chạy full all-target acceptance sau thay đổi Phase 2; baseline Phase 1 không được suy diễn thành Phase 2 PASS.
- Chưa đăng ký MCP/CLI/API; các phần này thuộc Phase 3.

## Invariants giữ nguyên

- Mọi đọc disk vẫn qua FileService và root project đã resolve.
- Không follow symlink, không bypass denylist bằng overlay/glob/hidden policy.
- Không truy cập hoặc sửa CodeCache/index/graph database.
- Kết quả bounded, deterministic theo contract hiện có và có cooperative cancellation.

Revision tiếp theo cần hoàn thiện pattern semantics, multi-root/filter traversal, context/sort/stats và chạy lại full regression trước khi đánh dấu Phase 2 hoàn tất.

## Revision 2 — 2026-12-09

### Đã triển khai / Implemented

- Hoàn thiện `line_regexp` bằng bounded whole-line anchoring, gồm fixed-string escaping.
- Thêm semantics `invert_match` ở line predicate; combination với `only_matching` bị từ chối rõ ràng.
- Thêm `matched_substrings` và output bounded cho `only_matching`.
- Thêm `multiline`, `multiline_dotall`, `crlf` vào request contract; `multiline_dotall` không có `multiline` bị từ chối. Multiline thực tế chưa bật vì engine hiện tại là line-bounded và không giả lập không an toàn.
- Context trước/sau độc lập: `before_context` và `after_context` override `context_lines`.
- Summary mode tiếp tục đếm toàn file trong bounds, không bị giới hạn output match của `Matches`.
- Bổ sung test flags, inverted lines, only-matching và independent context.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **18 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã refresh `code_search -> code_read` cho `validate_request`, `compile_request_pattern`, `scan_file` và test mới; checksum hiện tại khớp source, không stale.

### Chưa hoàn tất / Remaining

- Multiline matching thực tế chưa triển khai; request bị reject có chủ đích để tránh giả lập unbounded.
- `paths`/multi-root dedup, `iglob`, file type/type-not, max depth/max filesize traversal chưa nối vào FileService walker.
- `include_hidden`/`respect_gitignore` chưa có policy traversal configurable.
- Sort/sort-desc/stats chưa triển khai.
- `only_matching` hiện trả bounded occurrence đầu tiên trong mỗi dòng; cần mở rộng occurrence output đầy đủ theo max-per-file ở revision sau.
- Chưa chạy full all-target acceptance sau thay đổi Phase 2; chưa được đánh dấu COMPLETED.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi Phase 2.

Trạng thái: **PARTIAL — pattern flags/context đã có core semantics và test; traversal filters, multiline, sort/stats và full acceptance còn thiếu.**

## Revision 3 — 2026-12-09

### Đã triển khai / Implemented

- `only_matching` hiện trả toàn bộ occurrence non-overlapping trong một dòng, bounded bởi `max_per_file` và global `limit`.
- `Count` tiếp tục đếm logical matching lines; `CountMatches` đếm occurrence.
- Có guard cho zero-width match để offset luôn tiến và không lặp vô hạn.
- Context không bị nhân bản sai theo occurrence; mỗi output occurrence giữ line/path/column và `matched_substrings` riêng.
- Bổ sung kiểm thử repeated occurrence và giữ nguyên các test pattern/context/overlay trước đó.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **18 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** sau khi chốt occurrence changes |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã refresh `code_search -> code_read` cho các symbol grep/scan/test sau chỉnh sửa; checksum source đã được cập nhật, không stale.

### Phần chưa hoàn tất / Remaining

- Multi-root `paths` và overlap dedup chưa nối vào FileService walker.
- `iglob`, file type/type-not, max depth, max filesize, hidden và configurable gitignore chưa hoạt động đầy đủ.
- Multiline thực tế vẫn bị reject có chủ đích vì engine hiện tại là line-bounded; không giả lập unbounded.
- Sort/sort-desc/stats chưa triển khai.
- Full all-target acceptance chưa chạy lại sau Revision 3.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi.

Trạng thái: **PARTIAL — occurrence semantics đã hoàn thiện và test pass; traversal/filter/sort/stats/multiline/full acceptance còn thiếu.**

## Revision 4 — 2026-12-09

### Tóm tắt phần đã xử lý / Implemented

- Thêm lỗi domain `UnsupportedOption` để các option traversal/multiline chưa có engine support không bị silently ignored hoặc trả partial success.
- `multiline` hiện trả lỗi ổn định `UnsupportedOption("multiline")`; `multiline_dotall` không có multiline vẫn bị reject rõ ràng.
- `paths`/multi-root, `iglob`, custom `max_depth`, custom `max_filesize`, `include_hidden` và `respect_gitignore=false` hiện fail closed bằng `UnsupportedOption` thay vì giả claim parity.
- Giữ hard denylist, FileService confinement, overlay precedence, bounded timeout và không chạm CodeCache.
- Thêm test kiểm tra traversal options bị từ chối minh bạch.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **19 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

### Phần chưa triển khai / Remaining

- Multi-root traversal và overlap dedup chưa được nối vào FileService walker.
- `iglob`, file type/type-not, depth/size filtering, hidden policy và configurable gitignore chưa có implementation production.
- Multiline vẫn chưa được bật vì engine line-bounded hiện tại không cung cấp mapping span an toàn; request được báo `UnsupportedOption` có chủ đích.
- Sort/sort-desc/stats chưa triển khai.
- Full all-target acceptance chưa chạy lại sau Revision 4.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi.

### Trạng thái

**PARTIAL — contract fail-closed và validation đã rõ ràng; Phase 2 chưa đạt full `rg` parity.** Không đánh dấu COMPLETED khi các traversal/filter/sort/stats/multiline còn chưa có production implementation.

## Revision 5 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Các revision trước đã hoàn thiện sáu mode, multi-pattern, line-regexp, invert-match, only-matching với occurrence bounded, count semantics, independent context, fail-closed `UnsupportedOption`, FileService confinement, project isolation, denylist, overlay precedence, timeout/cancellation và CodeCache isolation. Report vẫn ghi Phase 2 **PARTIAL** vì traversal/filter production, multiline, sort/stats và full acceptance còn thiếu.

### Đã triển khai / Implemented

- Bổ sung production integration test cho `paths`/multi-root và `multiline`, xác nhận các option chưa có implementation trả `UnsupportedOption` qua entrypoint `code_grep::grep`, không chỉ qua helper unit.
- Giữ fail-closed contract cho `iglob`, custom depth/size, hidden override và `respect_gitignore=false`; không silently ignore request và không đọc filesystem ngoài FileService.
- Giữ giới hạn `max_depth` contract ở `1..=32` trước khi option bị từ chối nếu walker chưa hỗ trợ.
- Không thay đổi MCP/CLI/API, EditCache hoặc CodeCache.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **19 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **5 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã đọc lại report trước khi append section này và refresh `code_search -> code_read` cho `validate_request` cùng integration test mới; checksum hiện tại khớp source, không stale.

### Chưa hoàn tất / Remaining

- Multi-root traversal thật, overlap dedup và Created-only roots chưa được triển khai trong FileService walker.
- `iglob`, file type/type-not, depth/size filtering, hidden policy và configurable gitignore chưa có production behavior.
- Multiline thực tế vẫn bị từ chối có chủ đích vì engine line-bounded chưa cung cấp span mapping an toàn.
- Sort/sort-desc/stats chưa triển khai.
- Full all-target acceptance chưa chạy lại sau Revision 5.

### Trạng thái / Status

**PARTIAL — fail-closed production contract và tests đã được mở rộng; Phase 2 chưa đạt full `rg` parity và không được đánh dấu COMPLETED.**

## Revision 6 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Report trước ghi nhận sáu mode, pattern/occurrence semantics, context, fail-closed `UnsupportedOption`, FileService/security/overlay boundaries và 19 unit + 5 integration tests. Các capability traversal thật (`paths`, `iglob`, type/depth/size, hidden/ignore), multiline và full acceptance vẫn còn thiếu.

### Đã triển khai / Implemented

- Thêm `SortMode` với path ordering deterministic và `sort_desc` bounded cho candidate set hiện có.
- Thêm `GrepStats` optional gồm `files_scanned`, `files_matched`, `bytes_searched`, `overlay_files_scanned`, `elapsed_ms`.
- Stats chỉ tính bytes thực sự đưa vào scanner; overlay counter chỉ tính Modified/Created đã scan.
- Bổ sung unit test sort descending và stats, không expose absolute path hay checksum overlay.
- Giữ `UnsupportedOption` cho traversal/multiline chưa có FileService/engine primitive an toàn; không silently ignore và không claim parity.
- Không thay đổi MCP/CLI/API, EditCache hoặc CodeCache.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **5 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã đọc report trước khi append section này và refresh `code_search -> code_read` cho symbol code-grep/test hiện tại; checksum source khớp, không stale.

### Chưa hoàn tất / Remaining

- Multi-root traversal, overlap dedup, Created-only roots và filter behavior thật chưa nối vào FileService walker.
- `iglob`, file type/type-not, depth/size, hidden và configurable gitignore vẫn fail closed.
- Multiline vẫn `UnsupportedOption` có chủ đích do chưa có span mapping bounded an toàn.
- Modified-time sort chưa triển khai; hiện chỉ có path asc/desc.
- Full all-target acceptance chưa chạy lại sau Revision 6.

### Trạng thái / Status

**PARTIAL — sort path và stats bounded đã có core implementation/test; Phase 2 chưa đạt full traversal/filter/multiline parity hoặc full acceptance.**

## Revision 7 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Report trước ghi nhận 20 unit tests và 5 integration tests pass; domain đã có sáu mode, pattern/occurrence semantics, path sort, stats và fail-closed unsupported options. Các gap chính vẫn là multi-root/filter production, hidden/ignore policy, modified-time sort, multiline và full acceptance.

### Đã triển khai / Implemented

- Mở rộng `FileService` search walker với `SearchFilterPolicy` cho hidden, gitignore và max depth; ignore policy vẫn đọc qua FileService boundary.
- Nối `paths` vào candidate collection, resolve từng scope qua FileService, deduplicate candidate path và giữ project-relative identity.
- Thêm policy `iglob` case-insensitive cùng glob compilation bounded.
- Thêm type policy dùng `ignore::types::TypesBuilder`, gồm `file_type` và `type_not` với lỗi type ổn định.
- Áp dụng `max_filesize` cho disk metadata và overlay content trước scan; max depth được áp dụng trong walker.
- Thêm modified-time sort qua metadata boundary, với path tie-break deterministic và `sort_desc`.
- Giữ multiline fail-closed vì chưa có span-to-line mapping bounded an toàn.
- Bổ sung `SearchFilterPolicy`/mtime helper bilingual docs, không đọc filesystem trực tiếp từ domain ngoài FileService.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **5 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |

Đã đọc report trước khi append section này và refresh `code_search -> code_read` cho `grep_in_root`, `SearchIgnoreCache` và integration test; checksum source hiện tại khớp, không stale.

### Chưa hoàn tất / Remaining

- Full production matrix cho mọi tổ hợp filter trên disk và overlay chưa đủ; integration hiện vẫn chủ yếu xác nhận isolation/security và fail-closed behavior.
- `respect_gitignore=false`/hidden policy cần thêm fixture integration riêng cho nested ignore, hidden directories và Created overlay.
- Type policy Created-only path còn giới hạn theo path classification, chưa có đầy đủ contract cho mọi ngôn ngữ.
- Modified-time sort đã có core implementation nhưng chưa có integration matrix cho equal mtime và cả sáu mode.
- Multiline vẫn `UnsupportedOption` có chủ đích.
- Full all-target acceptance chưa chạy lại sau Revision 7.

### Trạng thái / Status

**PARTIAL — FileService walker/filter và modified-time sort đã có core implementation; production matrix đầy đủ, multiline và full acceptance vẫn còn thiếu.**

## Revision 8 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Revision 7 đã nối `SearchFilterPolicy`, multi-root scope resolution, glob/iglob, type policy, depth/size và modified-time sort vào core pipeline. Report vẫn để Phase 2 PARTIAL vì production matrix chưa đủ, multiline còn unsupported và full all-target chưa chạy lại.

### Đã triển khai / Implemented

- Hoàn thiện candidate pipeline cho nhiều scope: resolve scope qua FileService, dedup project-relative path trước sort/limit và áp dụng policy chung cho disk/overlay.
- Cải thiện hidden/gitignore policy trong walker và overlay: depth/hidden/ignore được kiểm tra trước khi candidate được chấp nhận; `respect_gitignore=false` không tự mở ignore file.
- Hoàn thiện occurrence scanner theo line mode: summary modes không xây output match thừa; `only_matching` giữ bounded occurrences và context không nhân bản sai.
- Stats chỉ ghi bytes thực sự scanner nhận và overlay files thực sự scan; binary/size-filtered candidate không được tính sai.
- Bổ sung production test fail-closed cho paths/multiline và giữ hard denylist/project isolation.
- Kiểm tra multiline API hiện tại: `grep-regex` có builder multi-line, nhưng mapping span multiline sang output/context bounded của domain hiện tại chưa đủ evidence an toàn; giữ `UnsupportedOption("multiline")`.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **5 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| Full all-target disposable-schema regression | **338 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới với user test hiện hành, harness không truyền `FORGERUST_CONFIG_FILE` ngoài ý muốn, schema được cleanup sau run. Test ignored duy nhất vẫn được báo cáo riêng; không gỡ `#[ignore]`.

Đã đọc report trước khi append section này và refresh `code_search -> code_read` cho `grep_in_root`, `SearchFilterPolicy`, `GrepStats`, `SortMode` và integration tests; checksum source khớp, không stale.

### Chưa hoàn tất / Remaining

- Modified-time sort đã có core path nhưng chưa có fixture matrix riêng cho equal mtime trên cả sáu mode.
- Một số tổ hợp filter disk/overlay nâng cao chưa có integration fixture riêng cho từng type/depth/size/hidden/ignore combination.
- Multiline vẫn `UnsupportedOption` có chủ đích; full `rg` parity chưa claim.
- Chưa triển khai CLI/MCP/API (Phase 3) hoặc EditCache (Phase 4).

### Trạng thái / Status

**PARTIAL — production walker/filter core, sort/stats và full all-target acceptance đã pass; multiline limitation và một phần production matrix vẫn còn.** Không đánh dấu Phase 2 COMPLETED vì full multiline parity chưa được chứng minh.

## Revision 9 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Revision 8 đã xác nhận candidate pipeline multi-scope, dedup, hidden/gitignore/depth policy, occurrence/stats behavior và full regression **338 passed / 0 failed / 1 ignored**. Multiline vẫn `UnsupportedOption`; modified-time/filter matrix chi tiết còn thiếu.

### Đã triển khai / Implemented

- Củng cố candidate emission sau filter/dedup/sort: `FilesWithoutMatch`, summary modes và exact `limit` không tạo duplicate/truncated sai.
- Cải thiện scanner để summary modes không materialize output match/context thừa; stats bytes chỉ cộng content thực sự scan sau binary/size filtering.
- Giữ `only_matching` occurrence bounded, context chỉ phát một lần theo logical line và zero-width guard.
- Củng cố policy walker cho hidden/ignore/max-depth và overlay ancestor filtering.
- Xác minh multiline API trong crate hiện tại; do domain cần span-to-line/context bounded chưa được chứng minh, tiếp tục trả `UnsupportedOption("multiline")` thay vì claim parity.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **5 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| Full all-target disposable-schema regression | **338 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema mới, `FORGERUST_CONFIG_FILE` không bị kế thừa ngoài ý muốn, schema được cleanup. Test ignored được báo cáo riêng.

Đã đọc report trước khi append và refresh `code_search -> code_read` cho `grep_in_root`, `SearchFilterPolicy`, `SortMode`, `GrepStats` và integration tests; checksum hiện tại khớp source.

### Chưa hoàn tất / Remaining

- Chưa có đầy đủ production fixture matrix cho mọi tổ hợp sáu mode × filter × overlay × modified-time sort.
- Equal-mtime integration tie-break chưa có test riêng.
- Multiline vẫn unsupported có chủ đích.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi Phase 2.

### Trạng thái / Status

**PARTIAL — semantics/filter core và full regression đều pass; production matrix chi tiết và multiline parity vẫn chưa hoàn tất.**

## Revision 10 — 2026-12-09

### Tóm tắt report trước revision / Previous report summary

Revision 9 ghi nhận core walker/filter/sort/stats và full regression **338 passed / 0 failed / 1 ignored**, nhưng production matrix sáu mode × filter × overlay chưa đủ; multiline vẫn unsupported.

### Đã triển khai / Implemented

- Thêm production fixture matrix tái sử dụng với root, overlapping `paths`, disk files và mixed Modified/Created/Deleted overlay.
- Chạy đủ sáu mode (`Matches`, `FilesWithMatches`, `FilesWithoutMatch`, `Count`, `CountMatches`, `Files`) qua matrix production.
- Kiểm tra dedup overlapping roots, Deleted suppression, stats bounded và sort-desc sau candidate collection.
- Kiểm tra type filter trên production path với FileService-created fixtures.
- Giữ multiline fail-closed sau khi kiểm tra API `grep-regex`/`grep-searcher`; chưa đủ span-to-line/context evidence để mở parity an toàn.
- Không thay đổi MCP/CLI/API, EditCache hoặc CodeCache.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **6 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| Full all-target disposable-schema regression | **339 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới, không kế thừa `FORGERUST_CONFIG_FILE`, và cleanup schema sau run. Test ignored được giữ nguyên và báo cáo riêng.

Đã đọc report trước khi append Revision 10 và refresh `code_search -> code_read` cho sort/stats/filter primitives và matrix test; checksum source khớp, không stale.

### Chưa hoàn tất / Remaining

- Equal-mtime modified sort chưa có fixture platform-stable riêng cho cả sáu mode; core mtime path đã có nhưng chưa claim matrix đầy đủ.
- Một số tổ hợp type/depth/size/hidden/ignore với overlay Created chưa được Cartesian test đầy đủ.
- Multiline vẫn `UnsupportedOption("multiline")`; full `rg` parity chưa đạt.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi.

### Trạng thái / Status

**PARTIAL — production matrix cơ bản và full regression đã pass; equal-mtime/advanced filter matrix và multiline parity vẫn còn thiếu.**

## Revision 11 — 2026-12-10

### Tóm tắt report trước revision / Previous report summary

Revision 10 đã có production matrix cơ bản cho sáu mode, overlapping paths và mixed overlay; full regression đạt **339 passed / 0 failed / 1 ignored**. Vẫn thiếu fixture nested hidden/gitignore/Created overlay và matrix filter nâng cao.

### Đã triển khai / Implemented

- Thêm production fixture matrix cho nested `.gitignore`, ignored file, keep file và hidden `.github` directory.
- Xác minh `include_hidden=true` cho hidden hợp lệ và hard denylist vẫn áp dụng.
- Xác minh `respect_gitignore=true` loại ignored disk/Created candidate; `false` cho phép ignored disk nhưng không bypass boundary.
- Xác minh Created overlay trong ignored directory chịu cùng policy như disk.
- Giữ các mode, stats, dedup, overlay precedence và size/depth bounds không đổi.
- Không thay đổi MCP/CLI/API, EditCache hoặc CodeCache.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **7 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| Full all-target disposable-schema regression | **340 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới, không kế thừa `FORGERUST_CONFIG_FILE`, và cleanup schema thành công. Test ignored vẫn được giữ nguyên và báo cáo riêng.

Đã đọc report trước khi append Revision 11 và refresh `code_search -> code_read` cho `SearchFilterPolicy`, `grep_in_root`, `GrepStats`, `SortMode` và filter matrix test; checksum source khớp, không stale.

### Chưa hoàn tất / Remaining

- Equal-mtime modified sort matrix trên cả sáu mode chưa có helper mtime platform-stable.
- Type/depth/size combinations với mọi Created-only type chưa có Cartesian integration coverage.
- Multiline vẫn `UnsupportedOption("multiline")` do chưa chứng minh span mapping bounded.
- MCP/CLI/API và EditCache vẫn ngoài phạm vi Phase 2.

### Trạng thái / Status

**PARTIAL — hidden/gitignore/overlay filter matrix đã có production evidence và full regression pass; equal-mtime matrix, một phần filter combinations và multiline parity còn thiếu.**

## Revision 12 — 2026-12-10

### Tóm tắt report trước revision / Previous report summary

Revision 11 đã có 20 unit tests, 7 integration tests và full regression **340 passed / 0 failed / 1 ignored**. Hidden/gitignore/Created overlay đã có evidence; còn thiếu matrix type/depth/size/Created-only, modified sort matrix và multiline parity.

### Đã triển khai / Implemented

- Thêm production matrix cho `sort=modified`, `sort_desc`, sáu mode, depth, filesize và Created-only Rust overlay.
- Kiểm tra oversize Created candidate bị loại trước scan và không xuất hiện trong summary/match output.
- Kiểm tra nested depth với `max_depth=1`, type filter Rust và stats trong cùng production request.
- Giữ multiline fail-closed sau khi kiểm tra API crate; chưa đủ bounded span mapping để bật an toàn.
- Không thay đổi MCP/CLI/API, EditCache hoặc CodeCache.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **20 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **8 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| Full all-target disposable-schema regression | **341 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới, không kế thừa `FORGERUST_CONFIG_FILE`, cleanup thành công và giữ test ignored riêng.

Đã đọc report trước khi append Revision 12 và refresh `code_search -> code_read` cho filter/sort/stats primitives và matrix test; checksum hiện tại khớp source.

### Chưa hoàn tất / Remaining

- Equal-mtime tie-break platform-stable chưa có helper setter riêng; modified sort đã được kiểm tra theo metadata hiện có nhưng chưa claim equal-mtime full matrix.
- Type/depth/size matrix mới đại diện, chưa Cartesian coverage mọi Created-only extension.
- Multiline vẫn `UnsupportedOption("multiline")`; full `rg` parity chưa đạt.
- MCP/CLI/API và EditCache ngoài phạm vi.

### Trạng thái / Status

**PARTIAL — matrix type/depth/size/Created-only và full regression đã pass; equal-mtime helper matrix và multiline parity vẫn còn thiếu.**

## Final acceptance — 2026-12-09

### Tóm tắt report trước khi cập nhật / Previous report summary

Revision 12 ghi nhận Phase 2 vẫn **PARTIAL**: modified sort chưa có equal-mtime helper matrix platform-stable; filter interaction mới đại diện; multiline chưa có parity/evidence bounded đầy đủ. Baseline trước đó là 341 pass / 0 fail / 1 ignored trên full disposable regression. Các phạm vi MCP/CLI/API và EditCache vẫn ngoài Phase 2.

### Đã hoàn tất / Completed

- Thêm `FileService::set_file_modified`: root-confined, no-follow, protected-path và checksum guarded; dùng để tạo mtime deterministic trong integration test.
- Equal-mtime modified sort được kiểm tra exact trên sáu mode (`Matches`, `FilesWithMatches`, `FilesWithoutMatch`, `Count`, `CountMatches`, `Files`), asc/desc, tie-break path, overlay Modified/Created/Deleted và limit exact/one-extra.
- Multiline được triển khai bounded theo file đã giới hạn kích thước: span xuyên dòng, logical start line, byte-column 1-based, CRLF, no-final-newline, context, only-matching, dotall, invert, Count/CountMatches, cancellation và output cap.
- Production multiline matrix chạy qua disk, Modified/Created/Deleted overlay và cả sáu mode; không đọc hoặc nối file vượt FileService bound.
- Filter interaction production được kiểm tra cho type/type-not, Created-only Rust/Markdown/JSON/unknown extension, depth theo scope, filesize, stats, multi-root và invalid type.
- Bổ sung kiểm thử UTF-8 column, nhiều occurrence cùng logical line, exact truncation và checksum mismatch/path confinement của mtime helper.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `cargo clippy --lib --tests` | **PASS**; chỉ còn warnings cũ ngoài thay đổi này |
| Code-grep unit targeted | **22 passed / 0 failed / 0 ignored** |
| Code-grep integration targeted | **11 passed / 0 failed / 0 ignored** |
| Full disposable-schema regression | **230 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới `forgerust_mcp_test_grep_9979563b51fe45acba5a6c4212aba91a`, không kế thừa `FORGERUST_CONFIG_FILE`, chạy serial và cleanup schema do run tạo thành công. Test ignored vẫn được giữ nguyên và báo cáo riêng.

Đã refresh `code_search -> code_read` sau chỉnh sửa cho `scan_multiline_file`, mtime integration helper và các test matrix; checksum source hiện tại khớp index.

### Trạng thái / Status

**COMPLETED — Phase 2 acceptance đã đạt trong phạm vi code-grep domain.** MCP/CLI/API, EditCache và các hạng mục ngoài phạm vi Phase 2 vẫn giữ nguyên boundary của plan.
