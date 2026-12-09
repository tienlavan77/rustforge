# `code_grep` Phase 3 — Revision 1: MCP Server Integration, Symbol Handoff và E2E Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/plan.md`, `docs/code-grep/report.md`, `docs/code-grep/phase-2/report.md`  
> Trạng thái: **PLANNED — Phase 1 và Phase 2 đã COMPLETED / ACCEPTED; Phase 3 chưa triển khai**

---

## 1. Tóm tắt baseline trước Phase 3

### Phase 1

Phase 1 đã hoàn tất security boundary, `EditOverlaySource`, core grep engine, FileService confinement, hard denylist, bounded output, timeout/cancellation và overlay semantics. Production integration và full repository acceptance đã pass.

### Phase 2

Phase 2 đã hoàn tất trong phạm vi `code_grep` domain:

- sáu mode grep;
- full pattern/occurrence/context/multiline semantics theo bounded contract;
- multi-root, glob/iglob, type/depth/size, hidden/gitignore;
- Modified/Created/Deleted overlay;
- path/modified/none sort, equal-mtime tie-break, stats và truncation;
- production matrix và full regression.

Evidence cuối report Phase 2:

- 22 code-grep unit tests pass;
- 11 code-grep integration tests pass;
- `cargo check --all-targets`, fmt, diff check và clippy pass;
- full disposable-schema regression: **230 passed / 0 failed / 1 ignored, exit 0**.

### Phase 3 chưa có

`code_grep` hiện chưa được expose qua MCP. Chưa có descriptor/registration/dispatch, chưa có validation đầy đủ cho array/union arguments, chưa có trusted Session wiring, audit telemetry hoặc symbol handoff sang `code_read`.

Phase 3 chỉ làm adapter/server integration và E2E evidence; không viết lại engine Phase 2.

---

## 2. Mục tiêu và phạm vi

### Mục tiêu

Expose `code_grep` qua MCP stdio cho session đã bind trusted `project_id`, với contract schema đầy đủ, validation fail-closed, overlay injection đúng boundary, structured audit/metrics và tùy chọn symbol handoff sang `code_read`.

### Trong phạm vi

1. MCP descriptor và registration cho `code_grep`.
2. `valid_arguments` hỗ trợ arrays, nullable arrays và nullable integers theo schema.
3. Dispatch từ Session tới `modules::tools::code_grep::grep`.
4. Trusted project/session context và `EditOverlaySource` injection mặc định `NoopEditOverlay`.
5. Chuẩn hóa mapping `CodeGrepError` thành MCP error response.
6. `include_symbols` batch lookup cho disk matches và handoff `symbol_key`/checksum sang `code_read`.
7. Structured audit/telemetry không log pattern/content/secret.
8. Production-path MCP stdio integration tests, end-to-end grep → read tests và full acceptance.
9. Cập nhật tài liệu agent/aggregate report theo workflow summary trước → append evidence mới.

### Ngoài phạm vi

- Không triển khai `EditCache`/`EditWorkspace` production lifecycle; đó là Phase 4.
- Không thay đổi `CodeCache` hoặc đưa staged content vào `CodeCache`.
- Không đăng ký `code_grep` trên unbound HTTP hoặc session không có trusted project context.
- Không nhận `project_id`, root, absolute path hoặc project override từ caller.
- Không thêm CLI/API adapter riêng ngoài shared MCP/domain path.
- Không sửa semantic engine đã được nghiệm thu Phase 2 trừ bug cần thiết để giữ adapter contract.

---

## 3. MCP input contract

Dùng schema trong `docs/code-grep/plan.md` làm nguồn chuẩn và giữ `additionalProperties: false`.

### Required behavior

- `mode != "files"`: yêu cầu đúng một trong `pattern` hoặc `patterns`.
- `mode == "files"`: không nhận pattern/patterns.
- `pattern` và `patterns` loại trừ nhau.
- `path` và `paths` loại trừ nhau.
- Array giới hạn `minItems`, `maxItems`, item type string và item length.
- Nullable union (`["array", "null"]`, `["integer", "null"]`) phải được validator xử lý đúng.
- Boolean, enum, integer range, string length và unknown property phải fail closed.
- Schema validation không được làm mất domain validation của `code_grep`.

### Security behavior

- Caller không được truyền `project_id`/root để override trusted context.
- Session chưa bind project phải nhận lỗi `project_context_required`.
- HTTP/unbound exposure phải bị từ chối nếu tool chỉ được phép trên bound stdio.
- Path, glob, denylist, overlay và all Phase 2 bounds vẫn do domain/FileService enforce; MCP chỉ là adapter.

---

## 4. Server wiring

### 4.1. Descriptor và registry

Trong `src/modules/mcp/server.rs`:

- Thêm descriptor `code_grep` với input schema đầy đủ và mô tả rõ Phase 2 options.
- Đăng ký tool trong đúng registry snapshot cho bound stdio session.
- Giữ behavior tool list/change notifications nhất quán với tool registry hiện hành.
- Không expose descriptor ở unbound context nếu dispatch cần trusted project.
- Kiểm tra descriptor không cho phép `project_id`, `root`, absolute path hoặc unsupported Phase 4 fields.

### 4.2. Session state

- Thêm `edit_overlay: Arc<dyn EditOverlaySource>` vào `Session`, mặc định `Arc<NoopEditOverlay>`.
- Không tạo global mutable overlay.
- Truyền `session.project_id` và workspace context hiện hành vào domain call.
- Nếu workspace chưa được triển khai, truyền `None` ổn định và giữ response contract.
- Không clone/serialize staged content qua MCP request/response.

### 4.3. Dispatch

Dispatch phải gọi cùng production entrypoint:

```text
MCP request
  -> schema/valid_arguments
  -> trusted Session context
  -> GrepRequest conversion
  -> code_grep::grep(file_service, overlay, request)
  -> optional symbol enrichment
  -> MCP JSON response
```

Không thêm filesystem read, SQL search hoặc glob implementation trong server adapter.

---

## 5. Error mapping

Tạo mapping ổn định tương tự `code_search_error`/`code_read_error`:

| Domain error | MCP error code/shape |
| --- | --- |
| InvalidRequest | `invalid_request` |
| InvalidPattern | `invalid_pattern` |
| InvalidGlob | `invalid_glob` |
| InvalidFileType | `invalid_file_type` |
| InvalidPath | `invalid_path` |
| DeniedPath | `denied_path` |
| Project context missing | `project_context_required` |
| Timeout | `search_timeout` |
| FileService boundary error | stable mapped filesystem/project error |
| Internal | non-sensitive internal error |

- Không leak OS absolute path, database details, secret content, overlay checksum hoặc stack trace.
- Không biến unsupported/validation error thành empty success.
- MCP response phải giữ `truncated`, stats, source/dirty và mode fields đúng domain contract.

---

## 6. Symbol handoff

### 6.1. Contract

Khi `include_symbols=true`, chỉ enrich:

- `mode == matches`;
- source là disk;
- số match trong bounded threshold, tối đa 50;
- file/path đã pass FileService security và checksum evidence.

Batch lookup theo `(project_id, normalized_relative_path, line)` hoặc contract index hiện hành, tránh N+1 query.

### 6.2. Handoff output

- Gắn `symbol_key` nếu index có symbol phù hợp.
- Giữ `symbol_key: null` nếu không resolve được; không đoán symbol từ tên path.
- Handoff sang `code_read` phải dùng cùng normalized path, symbol key và expected checksum.
- Overlay matches không được gắn committed-index symbol như thể đã được index.
- Symbol lookup failure không làm mất grep result; phải được ghi nhận bounded trong telemetry nếu cần.
- Không expose unresolved/deleted/stale relation là current/resolved.

### 6.3. Tests

- Disk match có symbol → `code_grep` trả symbol key hợp lệ.
- Disk match không có symbol → null, không error giả.
- Overlay Modified/Created match → không gắn committed symbol sai.
- `include_symbols=false` → không query index.
- Hơn 50 matches → skip enrichment theo contract, grep vẫn pass.
- `code_grep` → `code_read` với expected checksum đọc được symbol body theo shared boundary.

---

## 7. Audit và telemetry

Ghi structured `tracing` event cho mỗi invocation với metadata bounded:

- tool name/version;
- trusted `project_id` và optional workspace identifier theo policy;
- mode;
- pattern length/count, không ghi raw pattern;
- scope count;
- include_overlay/include_symbols;
- files scanned/matched;
- total matches;
- overlay hits;
- truncated;
- elapsed time;
- outcome/error category.

Không log:

- raw pattern nếu có thể chứa secret;
- file content, matched text hoặc context;
- absolute root/path ngoài policy;
- staged content, checksum nhạy cảm hoặc credentials.

Test audit success, validation failure, timeout và unbound rejection; phân biệt outcome trong telemetry.

---

## 8. Integration test plan

### MCP stdio production path

Bổ sung tests trong `tests/mcp_stdio.rs` hoặc test module phù hợp:

1. Bound stdio session list có `code_grep`.
2. Bound session gọi `code_grep` với literal/regex và nhận response đúng schema.
3. Sáu mode được dispatch qua MCP.
4. Arrays `patterns`, `paths`, `glob`, `iglob`, `file_type`, `type_not` validate đúng.
5. Nullable arrays/integers validate đúng.
6. Unknown property, wrong type, out-of-range value bị reject.
7. Unbound session bị từ chối.
8. Caller truyền `project_id`/root bị reject.
9. Project isolation giữa hai bound project được giữ.
10. Denylist/traversal/symlink errors không leak path.
11. Overlay Noop/default wiring giữ domain response.
12. `include_symbols` true/false và threshold behavior.
13. `code_grep -> code_read` symbol handoff end-to-end.
14. `CodeCache` hit/miss/size không bị thay đổi do `code_grep` disk scan.
15. Audit metadata không chứa raw content/pattern.

### Regression

Giữ nguyên toàn bộ Phase 1/2 tests. Mọi thay đổi server phải chạy:

- MCP stdio tests;
- code-grep unit/integration tests;
- code-search/code-read regression;
- project isolation/policy tests;
- full all-target disposable-schema regression.

---

## 9. Validation và acceptance

### Targeted

```text
cargo fmt --check
cargo check --all-targets
cargo test --lib code_grep --no-fail-fast -- --nocapture
cargo test --test code_grep --no-fail-fast -- --nocapture
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo clippy --lib --tests
git diff --check
```

### Full gate

- Full all-target disposable-schema regression, serial và exit `0`.
- Pass/fail/ignored tách riêng; không gỡ `#[ignore]`.
- Local evidence tách khỏi remote CI evidence.
- Ghi exact schema/run identifier, environment isolation và cleanup.
- Không cộng targeted runs thành full acceptance.

### MCP acceptance criteria

Phase 3 chỉ COMPLETED khi:

1. Bound stdio session discover và invoke được `code_grep`.
2. Unbound HTTP/stdio và caller project override bị từ chối.
3. Schema validator hỗ trợ đầy đủ arrays/unions/ranges mà contract yêu cầu.
4. Domain errors map ổn định, không leak sensitive details.
5. Overlay dependency được inject qua trait, mặc định Noop, không chạm CodeCache.
6. Symbol handoff chỉ enrich disk matches có evidence và không làm hỏng grep khi lookup miss.
7. Audit/telemetry bounded và không log content/secrets.
8. End-to-end `code_grep -> code_read` pass.
9. Phase 1/2 regression và full repository acceptance pass.
10. Report Phase 3 đọc/tóm tắt report cũ trước khi append evidence mới.

---

## 10. Report workflow

Sau mỗi implementation revision:

1. Đọc `docs/code-grep/phase-3/report.md` nếu tồn tại; nếu chưa tồn tại, ghi rõ và tạo report ban đầu.
2. Tóm tắt status, completed scope, validation, failures, ignored tests, blocked items và out-of-scope boundary.
3. So sánh evidence mới với summary cũ.
4. Viết section revision mới theo ngày.
5. Append, không xóa lịch sử.
6. Tách unit, integration, MCP E2E, full-suite, ignored, local và remote CI evidence.
7. Không đánh dấu COMPLETED từ descriptor/unit test riêng; phải có bound production MCP path và full acceptance.
8. Cập nhật `docs/code-grep/report.md` bằng summary Phase 3 mới sau khi detailed report ổn định.

---

## 11. Ranh giới Phase 4

Không làm trong Phase 3:

- `EditCache`/`EditWorkspace` lifecycle và persistence.
- `begin_edit_session` workspace binding.
- Production Modified/Created/Deleted event stream.
- Commit atomic write, conflict/base checksum resolution.
- CodeCache invalidation sau commit.
- Chờ worker/indexer để expose staged symbol relations.

Phase 3 chỉ phải giữ trait injection và workspace parameter boundary để Phase 4 có thể gắn implementation mà không viết lại MCP adapter/domain engine.
