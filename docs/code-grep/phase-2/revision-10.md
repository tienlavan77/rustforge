# `code_grep` Phase 2 — Revision 10: Production Matrix Completion và Acceptance Decision

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-2/report.md`, `revision-9.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — core semantics/filter và full regression PASS; production matrix chi tiết và multiline contract còn mở**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không triển khai lại

- Sáu mode grep và pattern/occurrence semantics.
- `only_matching` bounded occurrences, count modes, context độc lập và zero-width guard.
- Candidate pipeline multi-scope, dedup, hidden/ignore/depth policy.
- Overlay precedence và filter application cơ bản cho disk/overlay.
- Path/modified-time sort core, stats bounded.
- Hard denylist, FileService confinement, project isolation, timeout/cancellation và CodeCache isolation.
- Multiline đã được kiểm tra API; hiện giữ `UnsupportedOption("multiline")` vì chưa chứng minh mapping span → line/column/context bounded an toàn.
- Full disposable-schema regression: **338 passed / 0 failed / 1 ignored, exit 0**.

### Gap còn lại

1. Chưa có production fixture matrix đầy đủ cho sáu mode × filter × overlay × modified-time sort.
2. Equal-mtime integration tie-break chưa có test riêng.
3. Multiline vẫn unsupported có chủ đích.
4. MCP/CLI/API và EditCache vẫn ngoài Phase 2.

### Trạng thái chính xác

Phase 2 vẫn **PARTIAL**. Full regression pass không thay thế evidence cho matrix behavior; `UnsupportedOption` không phải full multiline parity. Revision 10 phải tạo evidence matrix có hệ thống và chốt trạng thái dựa trên acceptance contract đã được định nghĩa.

---

## 2. Mục tiêu Revision 10

1. Xây dựng một production fixture matrix tái sử dụng trong `tests/code_grep.rs`.
2. Chạy đủ sáu mode qua các filter chính và cả disk/Modified/Created/Deleted overlay.
3. Kiểm tra path/modified/none sort, ascending/descending, equal-mtime tie-break và limit-after-sort.
4. Xác minh stats, counts, occurrence, context và `truncated` không drift giữa các mode.
5. Chốt multiline: implement thật nếu bounded span mapping chứng minh được; nếu không, document limitation và giữ `PARTIAL` nếu full parity bắt buộc.
6. Chạy targeted + full acceptance sau matrix.
7. Append `Revision 10` vào `report.md` sau khi tóm tắt report cũ.

Không mở Phase 3 MCP/CLI/API, không triển khai EditCache production, không `code_read` overlay và không sửa CodeCache.

---

## 3. Invariants bắt buộc giữ nguyên

- FileService là boundary duy nhất cho path, metadata, content và ignore-file reads.
- Mọi scope project-relative, normalized, root-confined, no-follow và project-scoped.
- Hard denylist `.git`, `.env*`, private-key names và sensitive suffix không bị bypass bởi bất kỳ filter/overlay option nào.
- `EditOverlay > Disk`; Modified thay disk, Created bổ sung file, Deleted ẩn file.
- Disk và overlay Created dùng cùng filter policy.
- `code_grep` không phụ thuộc `CodeCache`, index hoặc graph DB.
- Bounds, timeout, cancellation, deterministic ordering và `truncated` semantics không bị yếu đi.
- Không leak absolute root, secret bytes, credentials, overlay checksum hoặc raw sensitive metadata.

---

## 4. Production fixture matrix

### 4.1. Fixture layout

Tạo helper disposable trong `tests/code_grep.rs` theo boundary hiện hành:

```text
src/a.rs
src/b.rs
src/c.rs
docs/readme.md
config/app.json
nested/deep/file.rs
nested/.gitignore
nested/ignored.rs
nested/keep.rs
.github/workflows/ci.yml
```

Overlay snapshot:

```text
Modified: src/a.rs
Created:  src/generated.rs
Created:  .config/tool.toml
Created:  nested/generated.rs
Deleted:  nested/keep.rs
```

- Tạo project/root/file qua FileService.
- Dùng UUID cho project/root.
- Cleanup chỉ resource do test sở hữu.
- Không ghi raw filesystem bypass boundary.

### 4.2. Filter dimensions

Chạy matrix với các dimension sau:

| Dimension | Cases |
| --- | --- |
| Scope | root, single file, `paths=["src", "docs"]`, overlapping roots |
| Glob | none, include, exclude, negation, `iglob` |
| Type | none, `rust`, `md`, `json`, type-not, unknown type |
| Depth | default, 1, 2, 32 |
| Size | default, custom, hard cap, oversize overlay |
| Hidden | false, true, explicit hidden path |
| Ignore | `respect_gitignore=true`, `false`, nested ignore/negation |
| Overlay | disabled, Modified, Created, Deleted, mixed |
| Sort | path/modified/none × asc/desc |

Không nhất thiết chạy Cartesian product vô hạn; chọn các combination đại diện có coverage rõ cho từng interaction boundary và ghi danh sách cases cụ thể trong test/report.

---

## 5. Sáu mode acceptance matrix

Với mỗi nhóm filter đại diện, chạy:

```text
matches
files_with_matches
files_without_match
count
count_matches
files
```

Assert riêng:

- `Matches`: occurrences, line/column, only-matching, context, max-per-file.
- `FilesWithMatches`: file predicate, no duplicates, source/dirty.
- `FilesWithoutMatch`: file predicate, binary policy consistent disk/overlay.
- `Count`: logical matching line count, independent of match output cap.
- `CountMatches`: occurrence count, repeated fixed/regex matches.
- `Files`: candidate metadata only; no content read and filter/size/type/depth behavior correct.

Các trường hợp bắt buộc:

1. `include_overlay=true` mixed Modified/Created/Deleted.
2. `include_overlay=false` disk-only view.
3. `paths` overlap dedup.
4. hidden + ignore policy combination.
5. type + depth + size combination.
6. `limit` exact boundary and one-extra item.
7. stats enabled/disabled.

---

## 6. Modified-time sort và equal-mtime tie-break

### 6.1. Disk fixture

Tạo ba file có match và set mtime kiểm soát qua helper boundary/test fixture. Không dùng current time làm tie-break. Ghi mtime test fixture trong memory/report dưới dạng relative ordering, không cần leak absolute path.

### 6.2. Tests

- `sort=modified`, asc và desc.
- Hai file cùng mtime → path ASC tie-break.
- Matches cùng path/line → column ASC tie-break.
- Overlay Modified/Created có ordering policy deterministic.
- Deleted không xuất hiện.
- Duplicate roots không đổi thứ tự/count.
- `limit` áp dụng sau sort.
- Chạy matrix trên cả sáu mode.

Nếu platform không đảm bảo set/read mtime ổn định, test phải dùng abstraction deterministic hoặc trả lỗi test setup rõ; không silently fallback sang path sort khi request yêu cầu modified.

---

## 7. Stats/count/truncated consistency

Kiểm tra sau filter → dedup → sort → limit:

- `files_scanned` chỉ đếm file thật sự scanner/metadata pipeline xử lý theo mode contract.
- `files_matched` đúng với file-level predicate.
- `bytes_searched` không tính candidate bị binary/size/filter loại trước scan.
- `overlay_files_scanned` chỉ Modified/Created thực sự scan.
- `Count` và `CountMatches` không bị sai do `max_per_file` output cap.
- Exact `limit`/`max_per_file` không false-positive `truncated`.
- Item thứ `limit+1` chứng minh `truncated=true`.
- Stats không lộ absolute path, raw mtime, staged checksum hoặc secret.

---

## 8. Multiline acceptance decision

### 8.1. Nếu implement thật

Chỉ mở multiline sau khi có evidence cho:

- bounded input and memory;
- span → line/column mapping;
- UTF-8/CRLF;
- context and only-matching;
- count/count-matches;
- disk/overlay;
- cancellation/timeout;
- output/limit/truncation.

Thêm tests cross-line, dotall, CRLF, no-final-newline, all relevant modes và overlay.

### 8.2. Nếu engine không đủ an toàn

- Giữ `UnsupportedOption("multiline")`.
- Không giả lập bằng cách nối file/repository vào String unbounded.
- Cập nhật report/schema/domain docs để nêu limitation rõ.
- Nếu full `rg` parity là acceptance bắt buộc, Phase 2 vẫn `PARTIAL`; không đánh dấu `COMPLETED` dù matrix và full regression pass.
- Phase 3 không được tự silently bỏ qua option; adapter phải trả cùng domain error.

---

## 9. Validation và report workflow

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

### Full

- Full all-target disposable-schema regression, serial `--test-threads=1`.
- Giữ quyền `LOCK TABLES` tối thiểu nếu HTTP test cần.
- Không truyền `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Ghi pass/fail/ignored và exact exit code.
- Cleanup schema/root/process chỉ thuộc run.
- Không cộng standalone runs thành aggregate PASS.

### Report update

Trước khi viết report:

1. Đọc `docs/code-grep/phase-2/report.md`.
2. Tóm tắt status, implementation, validation, failures, ignored tests, limitations và gaps.
3. So sánh evidence Revision 10 với summary.
4. Viết section `Revision 10 — <date>` chỉ cho thay đổi/evidence mới.
5. Append section và giữ toàn bộ lịch sử.
6. Tách unit, integration, full-suite, ignored và blocked evidence.

---

## 10. Definition of Done

Phase 2 chỉ được đánh dấu `COMPLETED` khi:

1. Production matrix có evidence cho sáu mode, filter chính, disk/overlay và multi-root.
2. Modified-time sort pass trên sáu mode, asc/desc và equal-mtime tie-break.
3. Stats/count/occurrence/context/truncated không regression.
4. Multiline implement an toàn hoặc documented unsupported contract được product owner chấp nhận; nếu full parity bắt buộc thì phải implement thật.
5. Security/project isolation/bounds/timeout/cancellation pass.
6. Phase 1 baseline pass.
7. Full all-target exit `0`, ignored tests báo cáo riêng.
8. Report Revision 10 có summary report cũ trước section mới và exact evidence.

Nếu multiline vẫn là acceptance bắt buộc nhưng unsupported, trạng thái phải giữ **PARTIAL**.

---

## 11. Ranh giới Phase 3/4

Không làm trong Revision 10:

- MCP descriptor/registration, Session/ToolRegistry wiring.
- JSON schema runtime/`valid_arguments` changes.
- CLI/HTTP adapter hoặc symbol enrichment.
- EditCache/EditWorkspace production integration.
- `code_read` overlay integration.
