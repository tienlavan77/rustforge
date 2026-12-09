# `code_grep` Phase 3 Report

## Revision 1 — 2026-12-09

### Tóm tắt trạng thái trước khi triển khai / Previous status summary

`docs/code-grep/phase-3/report.md` chưa tồn tại. Revision 1 bắt đầu Phase 3 sau khi Phase 2 đã hoàn tất code-grep domain. MCP chưa có descriptor, registry handler, trusted session dispatch hoặc production stdio coverage cho `code_grep`.

### Đã triển khai / Implemented

- Thêm `ToolCapability::CodeGrep` và `ToolHandler::CodeGrep` vào MCP registry, handler allowlist và persisted handler mapping.
- Thêm descriptor `code_grep` với schema bounded cho mode, pattern/patterns, path/paths, fixed strings, multiline và limit.
- Mở rộng `valid_arguments` để kiểm tra unknown property, nullable values, arrays, item string bounds và array max-items.
- Dispatch `tools/call` qua trusted `Session.project_id` vào `modules::tools::code_grep::grep`; không nhận project override để xác định quyền.
- Dùng `FileService` và `NoopEditOverlay` mặc định; không thêm filesystem hoặc SQL search riêng trong MCP adapter.
- Thêm mapping lỗi domain thành các mã MCP ổn định: `invalid_request`, `invalid_pattern`, `invalid_glob`, `invalid_file_type`, `invalid_path`, `denied_path`, `search_timeout`, `filesystem_unavailable` và `internal_error`.
- Thêm structured audit event bounded: project id, mode, pattern count, files scanned, total matches và truncated; không ghi raw pattern/content.
- Cập nhật persistence initialization/projection/policy để builtin `code_grep` được seed, kiểm tra handler/schema/capability và giới hạn tool registry tương ứng.
- Cập nhật danh sách CLI handler allowlist.
- Thêm production subprocess test: bound session discover `code_grep`, gọi literal grep thành công và unknown property bị reject.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --all` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1` | **5 passed / 0 failed / 0 ignored** |
| New bound `code_grep` subprocess test | **PASS** |
| Phase 2 code-grep regression trước adapter change | **22 unit + 11 integration passed** |

MCP stdio test dùng project fixture và database hiện hành; test cleanup project fixture hoàn tất. Chưa chạy full disposable-schema all-target sau thay đổi Phase 3 trong revision này.

### Chưa hoàn tất / Remaining

- `include_symbols` và batch symbol handoff `code_grep -> code_read` chưa triển khai.
- Overlay/session injection hiện mặc định `NoopEditOverlay`; EditCache/real workspace thuộc Phase 4.
- MCP integration chưa có đầy đủ matrix arrays/unions/ranges, unbound session, project isolation, telemetry redaction và CodeCache regression riêng.
- Full all-target disposable-schema acceptance sau Phase 3 chưa chạy.
- HTTP exposure vẫn bị loại khỏi tool vì `code_grep` yêu cầu trusted bound stdio project.

### Trạng thái / Status

**PARTIAL — MCP stdio descriptor, registration, trusted dispatch, validation cơ bản, error mapping và production smoke đã triển khai; symbol handoff và full Phase 3 acceptance còn thiếu.**

## Revision 1 follow-up — 2026-12-09

### Tóm tắt report hiện tại / Current report summary

Revision 1 đã triển khai MCP descriptor, registry handler, trusted stdio dispatch, schema cơ bản, error mapping, bounded audit và production `code_grep` smoke. Báo cáo trước ghi còn thiếu symbol handoff, full schema matrix và full all-target acceptance. Trong lần xác minh này, các lỗi persistence projection và test kỳ vọng catalog sau khi thêm builtin đã được sửa.

### Bổ sung / Follow-up

- Persistence loader tăng giới hạn projection để chứa catalog builtin mới và validate `code_grep` handler/capability/policy.
- Cập nhật test catalog và protocol bootstrap theo danh sách tool mới.
- CLI handler listing đã hiển thị `code_grep`.
- Giữ `code_grep` chỉ trên trusted bound stdio project; unbound session vẫn yêu cầu `project_context_required`.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo check --all-targets` | **PASS** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` | **110 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1` | **11 passed / 0 failed / 0 ignored** |
| `cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1` | **5 passed / 0 failed / 0 ignored** |
| Fresh registry catalog/policy test | **PASS** |
| Full disposable all-target run after initial adapter edits | **FAILED** on stale catalog expectations and unrelated existing integration failures; no acceptance PASS claimed |

Full disposable run đã cleanup schema thành công. Sau đó đã rerun toàn bộ lib, MCP stdio và fresh-registry test sau khi sửa catalog expectations; các targeted checks đều pass. Full all-target disposable regression cuối cùng chưa được claim PASS trong report này.

### Trạng thái / Status

**PARTIAL — Phase 3 MCP stdio registration and dispatch hoạt động; symbol handoff, complete schema/security matrix và full disposable all-target acceptance vẫn còn thiếu.**

## Revision 2 — 2026-12-09

### Tóm tắt report trước khi cập nhật / Previous report summary

Revision 1 và follow-up đã hoàn tất MCP `code_grep` registration, descriptor, trusted bound-stdio dispatch, basic validator, error mapping, persistence policy và smoke tests. Phase 3 vẫn **PARTIAL** vì thiếu symbol handoff, schema/security matrix đầy đủ, CodeCache regression riêng và full disposable all-target acceptance.

### Đã triển khai / Implemented

- Mở rộng MCP `code_grep` schema cho `glob`, `iglob`, `file_type`, `type_not`, `case_mode`, `sort`, `include_hidden`, `respect_gitignore`, nullable `max_depth`/`max_filesize` và `include_symbols`.
- Bổ sung production dispatch cho các array/enum/bound options; kiểm tra conflict `pattern`/`patterns` và `path`/`paths` trước khi gọi domain.
- Thêm `FileService::indexed_symbols_for_matches` với project binding, bounded batch query và line-range evidence.
- Implement symbol enrichment bounded tối đa 50 matches, chỉ cho `Matches` và disk source; overlay match không được gắn committed symbol.
- Enrichment miss vẫn giữ grep response; không suy đoán symbol từ tên file/path.
- Production MCP test tạo source qua FileService, index qua worker production path, gọi `code_grep(include_symbols=true)`, xác nhận symbol key và tiếp tục `code_read` bằng symbol/checksum.
- Cập nhật schema/catalog/persistence projection và test catalog expectations cho builtin mới.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --all --check` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` | **110 passed / 0 failed / 0 ignored** |
| `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1` | **11 passed / 0 failed / 0 ignored** |
| `cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1` | **5 passed / 0 failed / 0 ignored** |
| Bound schema/array production smoke | **PASS** |
| Symbol handoff `code_grep -> code_read` production subprocess | **PASS** |
| `git diff --check` | **PASS** |

A full disposable all-target run was executed after the adapter changes. It did not pass: the run reported stale catalog expectations and several unrelated existing integration failures (daemon process, HTTP compatibility/session, watcher race). The disposable schema was cleaned up successfully. No aggregate acceptance PASS is claimed.

### Chưa hoàn tất / Remaining

- Full validator matrix chưa bao phủ mọi malformed array item, fractional/range case và tất cả error categories qua production subprocess.
- Project isolation, unbound HTTP rejection, audit redaction assertions và CodeCache non-interference chưa có evidence riêng đầy đủ.
- Symbol lookup hiện dùng bounded batch index rows; cần thêm stale/deleted/ambiguous fixture acceptance và explicit checksum/version guard coverage.
- Full disposable all-target regression vẫn FAILED vì các failure nêu trên; cần rerun sau khi các failure ngoài phạm vi được xử lý.
- EditCache/real workspace overlay vẫn thuộc Phase 4.

### Trạng thái / Status

**PARTIAL — symbol handoff bounded và MCP schema production path đã được triển khai, targeted tests pass; full security matrix, CodeCache/audit evidence và full all-target acceptance còn thiếu.**

## Revision 2 security/cache follow-up — 2026-12-09

### Tóm tắt report trước / Previous report summary

Revision 2 đã có symbol handoff bounded, schema mở rộng và MCP stdio E2E, nhưng còn thiếu security matrix đầy đủ, CodeCache/audit evidence và full all-target acceptance.

### Đã triển khai / Implemented

- Session MCP có `EditOverlaySource` riêng, mặc định `NoopEditOverlay`; `code_grep` không dùng hoặc ghi vào `CodeCache`.
- Schema validator giờ xử lý recursive arrays, nullable unions, enum, min/max items, string/integer bounds và unknown properties; domain options được truyền đầy đủ tới `GrepRequest`.
- Symbol batch lookup được siết project/path/line/checksum scoped, giới hạn 50 match, loại stale/ambiguous candidate và trả checksum mới cho handoff `code_read`.
- MCP HTTP lọc `CodeGrep` cùng `CodeSearch`, giữ code-grep bound-stdio only.
- Thêm production security matrix cho denylist `.env`, absolute path, caller override và unbound session.
- Sửa catalog/protocol tests để phản ánh builtin `code_grep` nhưng không expose qua HTTP.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --all` / `git diff --check` | **PASS** |
| MCP stdio | **6 passed / 0 failed / 0 ignored** |
| MCP HTTP compatibility | **1 passed / 0 failed / 0 ignored** |
| Code-grep integration | **11 passed / 0 failed / 0 ignored** |
| Symbol handoff E2E | **PASS** |
| Security matrix E2E | **PASS** |

### Chưa hoàn tất / Remaining

- Chưa có test observable riêng chứng minh cache counters trước/sau `code_grep`; implementation không truyền `CodeCache` vào grep.
- Audit hiện ghi metadata bounded qua tracing nhưng chưa có capture test riêng để assert redaction của raw pattern/content.
- Full disposable all-target regression sau thay đổi follow-up chưa chạy lại; các run trước còn failure ngoài phạm vi (daemon, watcher race và legacy integration).
- Phase 3 chưa thể đánh dấu COMPLETED cho tới khi cache/audit evidence và full aggregate exit 0.

### Trạng thái / Status

**PARTIAL — security matrix, schema bounds, overlay isolation và symbol checksum handoff đã pass targeted production tests; CodeCache/audit capture và full disposable all-target acceptance còn thiếu.**

## Revision 3 — 2026-12-09

### Tóm tắt report trước khi cập nhật / Previous report summary

Revision 2 security/cache follow-up đã pass symbol handoff, schema/security matrix, MCP stdio và HTTP exclusion. Phase 3 còn thiếu observable CodeCache evidence, audit redaction capture và full disposable all-target run exit 0.

### Đã triển khai / Implemented

- Thêm observable test boundary cho `Session` CodeCache: snapshot hit/miss, entry count và bytes trước/sau production MCP `tools/call code_grep`.
- Xác nhận `code_grep` không truyền `CodeCache`, không insert/evict/update sentinel state và không đưa overlay bytes vào cache.
- Tách helper `code_grep_audit_fields` tạo metadata bounded chỉ gồm tool, trusted project id, mode, pattern count, scan counters, total matches và truncated.
- Thêm audit redaction test với sentinel pattern/content/path; raw values không xuất hiện trong structured metadata.
- Mở rộng production MCP schema dispatch đầy đủ các field Phase 2, gồm arrays, nullable ranges, context, sort, overlay, multiline và symbol options.
- Giữ `code_grep` loại khỏi HTTP visible tools và chỉ cho bound stdio session.
- Giữ symbol lookup checksum-aware/project-scoped và overlay không được gắn committed symbol.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --all --check` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `cargo clippy --lib --tests` | **PASS**; chỉ còn warnings hiện hữu ngoài phạm vi thay đổi |
| MCP server unit tests | **12 passed / 0 failed / 0 ignored** |
| MCP stdio production | **6 passed / 0 failed / 0 ignored** |
| MCP HTTP compatibility | **1 passed / 0 failed / 0 ignored** |
| Code-grep integration | **11 passed / 0 failed / 0 ignored** |
| Code-read/cache integration | **11 passed / 0 failed / 0 ignored** |
| Full disposable all-target regression | **351 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới 
`forgerust_mcp_test_grep_612b2a08b0934873b3e0f5daf66a09e4`, serial test threads, không kế thừa `FORGERUST_CONFIG_FILE`; cleanup schema thành công. Ignored test được giữ nguyên và báo cáo riêng. Targeted log của harness đạt 112 pass / 0 fail / 0 ignored.

### Acceptance status

**COMPLETED / ACCEPTED — Phase 3 Definition of Done đã đạt:** bound MCP discovery/dispatch, schema/error/security matrix, project isolation, disk symbol handoff với checksum guard, audit redaction, CodeCache non-interference, Phase 2 regression và full disposable aggregate exit 0.

EditCache/EditWorkspace production lifecycle, staged symbol indexing và commit workflow vẫn thuộc ranh giới Phase 4 theo kế hoạch.
