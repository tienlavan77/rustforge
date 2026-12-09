# `code_grep` Phase 3 — Revision 3: Chứng minh CodeCache, Audit Redaction và Full Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-3/report.md`, `revision-2.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — symbol/schema/security targeted PASS; CodeCache observable evidence, audit capture và full aggregate acceptance còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không triển khai lại

Các revision trước đã có evidence production cho:

- MCP `code_grep` builtin registry, descriptor, persistence projection và bound stdio dispatch.
- Validator arrays, nullable unions, enum/range/string bounds và conflict validation.
- Trusted `Session.project_id`, unbound/HTTP exclusion, project/path security matrix và denylist.
- `EditOverlaySource` session injection với `NoopEditOverlay` mặc định.
- Bounded symbol batch lookup, checksum/version/path/line guards và E2E `code_grep -> code_read`.
- Domain-to-MCP error mapping và schema/security production tests.
- Targeted evidence: lib, code-grep integration, MCP stdio, HTTP compatibility, symbol handoff và security matrix đều pass theo report.

### Gap thực tế còn lại

1. Chưa có test observable riêng chứng minh cache counters/state trước và sau MCP `code_grep` không thay đổi.
2. Structured audit có bounded metadata nhưng chưa có capture test chứng minh raw pattern/content không xuất hiện.
3. Full disposable all-target regression sau follow-up chưa chạy lại với exit `0`; các run trước có stale catalog và failure daemon/watcher/legacy integration.
4. Chưa thể đánh dấu Phase 3 COMPLETED chỉ từ targeted tests.

Revision 3 không được lặp lại symbol handoff/schema/security implementation đã pass. Mục tiêu là tạo evidence độc lập, reproducible và phân biệt rõ product defect với harness/environment failure.

---

## 2. Mục tiêu Revision 3

1. Tạo observable CodeCache test qua production MCP path.
2. Tạo audit capture test xác nhận redaction và bounded fields.
3. Sửa mọi product failure phát hiện trong aggregate; không che bằng ignore hoặc nới assertion.
4. Chạy full disposable all-target sau code change cuối cùng.
5. Nếu còn failure ngoài code-grep, tái hiện standalone, ghi nguyên nhân và chứng minh không phải regression; không gọi aggregate PASS khi exit khác `0`.
6. Chỉ đánh dấu Phase 3 COMPLETED khi đủ acceptance evidence và report được append đúng workflow.

Không làm EditCache/EditWorkspace production, không đưa overlay vào CodeCache, không expose HTTP/unbound và không thay đổi Phase 2 engine semantics ngoài bug adapter thực sự cần sửa.

---

## 3. Invariants bắt buộc

- `code_grep` không nhận `CodeCache` và không insert/evict/update disk entries.
- `code_read` vẫn dùng shared `CodeCache` theo contract hiện hành.
- Overlay bytes không được cache vào `CodeCache`.
- `project_id`/workspace context đến từ trusted Session, không từ request.
- Audit không ghi raw pattern, matched text, context, file content, secret, staged bytes hoặc sensitive checksum.
- Không expose `code_grep` qua unbound HTTP.
- Full test evidence phải tách targeted, aggregate, ignored, blocked và remote CI.
- Không sửa test để biến failure thật thành pass; không gỡ `#[ignore]`.

---

## 4. Observable CodeCache non-interference

### 4.1. Test boundary

Dùng API/telemetry public hiện có của `CodeCache` hoặc bổ sung test-only observable tối thiểu trong đúng module; không truy cập private state bằng unsafe/reflection và không phụ thuộc implementation detail không ổn định.

Capture snapshot trước MCP invocation:

- hit count;
- miss count;
- entry count/bytes nếu API hiện hành expose an toàn;
- cache generation/version nếu có;
- known sentinel entry key và checksum.

Thực hiện:

1. Seed/đọc một disk file qua `code_read` để tạo sentinel cache entry.
2. Capture cache snapshot.
3. Gọi MCP `code_grep` disk-only trên cùng project với match và không match.
4. Gọi MCP `code_grep` với nhiều file/limit/filter để kiểm tra scan bounded.
5. Capture snapshot lại.
6. Đọc lại sentinel qua `code_read` và kiểm tra checksum/content/cache behavior.

Assert:

- `code_grep` không làm tăng hit/miss/bytes/entry state ngoài counter semantics đã document; tốt nhất counters và entries không đổi.
- Sentinel không bị evict bởi grep scan.
- Không có staged/grep content trong cache key hoặc entry.
- `include_overlay=true/false` không làm `CodeCache` chứa overlay bytes.
- Project A không làm thay đổi cache entry của project B ngoài shared metrics đã document.

Nếu cache counters tăng do `code_read` verification, tách snapshot từng operation và không quy kết nhầm cho `code_grep`.

### 4.2. Production path bắt buộc

Test phải đi qua:

```text
bound MCP stdio -> tools/call code_grep -> domain grep
```

Không chỉ gọi helper `grep()` trực tiếp. Có thể dùng test support để quan sát cache trước/sau nhưng invocation phải là production MCP path.

---

## 5. Audit capture và redaction

### 5.1. Capture mechanism

Dùng tracing subscriber/capture layer test-only hoặc sink structured event hiện hành. Không parse text log không ổn định nếu hệ thống đã có structured fields.

Capture tối thiểu cho các invocation:

- success;
- invalid pattern/request;
- denied path;
- timeout hoặc bounded failure;
- symbol lookup miss/handoff skip.

### 5.2. Allowed fields

Assert event chỉ chứa metadata bounded:

- tool name/version;
- trusted project/session identifier theo logging policy;
- mode;
- pattern length/count, không raw pattern;
- scope count;
- files scanned/matched;
- total matches;
- overlay hits;
- truncated;
- elapsed milliseconds;
- stable outcome/error category.

### 5.3. Forbidden values

Dùng sentinel strings duy nhất trong test để kiểm tra không leak:

- raw regex/literal pattern;
- matched source line;
- context text;
- secret-like file content;
- absolute project root;
- staged bytes;
- private checksum/index internals.

Assert forbidden sentinel không xuất hiện trong bất kỳ structured field/value nào của event. Pattern length/count có thể xuất hiện nếu đúng bounded value.

### 5.4. Failure behavior

- Audit capture không được làm request fail hoặc thay đổi response.
- Logging failure không được leak content khi fallback.
- Timeout/error event vẫn bounded và có category ổn định.
- Không ghi full `Debug` của request/response chứa pattern hoặc matches.

---

## 6. Full regression failure triage

### 6.1. Chạy aggregate đúng cách

- Tạo disposable schema mới.
- Dùng serial test threads nếu harness yêu cầu.
- Không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Cấp DB privilege tối thiểu cho test schema.
- Cleanup schema/process/fixture thuộc run.
- Ghi exact command, SHA, environment isolation, pass/fail/ignored và exit code.

### 6.2. Phân loại mỗi failure

| Loại | Cách xử lý |
| --- | --- |
| Product regression | Sửa production code/test contract, rerun aggregate |
| Stale expected catalog/schema | Cập nhật fixture expectation đúng builtin mới, rerun |
| Harness/config contamination | Cô lập env và rerun reproducibly |
| DB privilege/schema setup | Sửa disposable setup tối thiểu, không sửa production DB |
| Daemon/process readiness | Rerun standalone với lifecycle/cleanup đúng; ghi evidence |
| Watcher timing race | Rerun serial/standalone; chỉ phân loại noise khi có reproduction evidence |
| Unrelated pre-existing failure | Chứng minh baseline cùng SHA/branch và ghi blocked/known limitation |

Không được gom nhiều standalone pass thành aggregate pass. Nếu aggregate exit `101` hoặc khác `0`, status vẫn FAILED/BLOCKED cho đến khi có full run exit `0` hoặc acceptance owner chấp nhận documented exception rõ ràng.

### 6.3. Acceptance evidence

Full acceptance report phải nêu:

- exact total passed/failed/ignored;
- exit code;
- test command and environment;
- schema/process cleanup;
- failures and their verified classification;
- local vs remote CI distinction.

---

## 7. Regression matrix cần giữ

Sau CodeCache/audit changes, chạy lại:

- Phase 2 code-grep unit/integration;
- MCP stdio discovery/dispatch/schema tests;
- symbol handoff E2E;
- security/project isolation matrix;
- HTTP compatibility that verifies `code_grep` remains excluded;
- `code_read` cache tests;
- full all-target disposable-schema regression.

Không thay đổi expected catalog/tool counts ngoài những thay đổi builtin `code_grep` đã được report; nếu thay đổi phải cập nhật mọi projection/registry fixture nhất quán.

---

## 8. Targeted validation

```text
cargo fmt --all --check
cargo check --all-targets
cargo test --lib --no-fail-fast -- --test-threads=1
cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo clippy --lib --tests
git diff --check
```

Nếu có test file riêng cho audit/cache, chạy và báo cáo riêng. Targeted PASS không thay thế full aggregate.

---

## 9. Definition of Done

Phase 3 chỉ được đánh dấu **COMPLETED / ACCEPTED** khi:

1. Bound stdio MCP discovery/dispatch pass.
2. Schema/array/union/range/error matrix pass qua production path.
3. Unbound/project override/project isolation/security matrix pass.
4. Symbol handoff disk → `code_read` pass với project/checksum guard.
5. Audit capture chứng minh redaction của pattern/content/context/secret.
6. Observable CodeCache test chứng minh grep không insert/evict/update cache entries.
7. Overlay bytes không xuất hiện trong CodeCache.
8. Phase 2 regression không đổi.
9. Full disposable all-target regression exit `0`; ignored test tách riêng.
10. Report Phase 3 có summary report cũ trước section mới và exact evidence.

Nếu thiếu audit capture, CodeCache observable evidence hoặc full aggregate exit `0`, giữ **PARTIAL**; không đánh dấu hoàn tất dựa trên targeted tests.

---

## 10. Quy trình cập nhật report bắt buộc

Trước khi ghi `docs/code-grep/phase-3/report.md`:

1. Đọc toàn bộ report hiện tại, bao gồm Revision 1, follow-up, Revision 2 và security/cache follow-up.
2. Tóm tắt status, completed scope, targeted evidence, aggregate failures, ignored tests, blocked items và out-of-scope boundary.
3. So sánh evidence mới; không ghi lại symbol/schema/security work cũ như mới.
4. Viết section `Revision 3 — 2026-12-09` chỉ cho thay đổi/evidence mới.
5. Append và giữ nguyên lịch sử.
6. Tách unit, MCP integration, E2E, cache, audit, full-suite, ignored, blocked và remote CI evidence.
7. Chỉ ghi COMPLETED nếu Definition of Done đạt đầy đủ.
8. Nếu full run fail, ghi chính xác FAILED/BLOCKED và nguyên nhân đã xác minh.

Sau đó cập nhật aggregate `docs/code-grep/report.md` chỉ bằng summary mới, không xóa report chi tiết.

---

## 11. Ranh giới Phase 4

Không làm trong Revision 3:

- `EditCache`/`EditWorkspace` production implementation.
- Workspace lifecycle hoặc begin/commit edit session.
- Staged symbol indexing/publication.
- Atomic commit/conflict/base checksum workflow.
- CodeCache invalidation sau commit.
- Đưa staged content vào shared CodeCache.
