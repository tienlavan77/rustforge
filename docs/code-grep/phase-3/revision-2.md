# `code_grep` Phase 3 — Revision 2: Hoàn thiện Schema Matrix, Symbol Handoff và Full Acceptance

> Ngày: 2026-12-09  
> Tài liệu đầu vào: `docs/code-grep/phase-3/report.md`, `revision-1.md`, `docs/code-grep/plan.md`  
> Trạng thái: **PARTIAL — MCP stdio registration/dispatch và smoke test PASS; symbol handoff, security matrix và full acceptance còn thiếu**

---

## 1. Tóm tắt report hiện có

### Đã hoàn thành — không triển khai lại

Revision 1 và follow-up đã triển khai và kiểm chứng:

- `ToolCapability::CodeGrep`/`ToolHandler::CodeGrep` trong registry, handler allowlist và persistence mapping.
- Builtin MCP descriptor `code_grep` với schema bounded.
- `valid_arguments` cho unknown property, nullable values, arrays, item string bounds và max-items cơ bản.
- Trusted bound-stdio dispatch qua `Session.project_id` tới domain `code_grep::grep`.
- Không nhận project/root override từ caller.
- `FileService` boundary và `NoopEditOverlay` mặc định.
- Domain-to-MCP error mapping cơ bản.
- Structured audit event bounded, không log raw pattern/content.
- Persistence/catalog/CLI allowlist cập nhật và test catalog pass.
- Production bound subprocess smoke: discover tool, literal grep thành công, unknown property bị reject.

Validation hiện có:

- `cargo fmt --all`: PASS.
- `cargo check --all-targets`: PASS.
- Full lib: **110 passed / 0 failed / 0 ignored**.
- `code_grep` integration: **11 passed / 0 failed / 0 ignored**.
- MCP stdio: **5 passed / 0 failed / 0 ignored**.
- Fresh registry catalog/policy: PASS.

### Gap còn lại

1. `include_symbols` và batch handoff `code_grep -> code_read` chưa triển khai.
2. Chưa có matrix đầy đủ cho arrays/unions/ranges, unbound rejection, project isolation, redaction và CodeCache regression.
3. Full disposable all-target sau Phase 3 chưa đạt acceptance; run trước có failure stale catalog và unrelated integration failures, sau targeted fixes chưa có aggregate PASS mới.
4. Overlay vẫn `NoopEditOverlay` theo đúng Phase 3 boundary; EditCache thật thuộc Phase 4.
5. `code_grep` không được expose HTTP/unbound nếu thiếu trusted project context.

Revision 2 phải tạo evidence mới cho các gap trên; không ghi lại smoke/registry implementation cũ như thay đổi mới.

---

## 2. Mục tiêu Revision 2

1. Implement symbol handoff bounded, project-scoped và checksum-aware.
2. Hoàn thiện MCP schema/validator matrix cho mọi array, nullable union, enum, integer/string bound và unknown property.
3. Kiểm tra security boundary qua bound/unbound session, project isolation, caller override, path/denylist/overlay error mapping.
4. Kiểm tra audit redaction và CodeCache non-interference.
5. Chạy lại full disposable all-target acceptance sau mọi sửa đổi.
6. Cập nhật report theo quy trình: đọc report hiện tại, tóm tắt, append Revision 2 và tách evidence chính xác.

Không triển khai EditCache/EditWorkspace production, không đưa staged content vào CodeCache, không thêm HTTP/CLI adapter riêng và không viết lại Phase 2 engine.

---

## 3. Invariants Phase 3

- `project_id` chỉ đến từ trusted bound `Session`; caller không thể override.
- `code_grep` chỉ được gọi khi session có project context hợp lệ.
- Mọi path và metadata vẫn qua FileService/path policy; MCP adapter không tự đọc filesystem hoặc SQL search.
- Hard denylist, traversal, symlink confinement và bounds của Phase 2 luôn được giữ.
- Overlay trait injection tách khỏi CodeCache; `NoopEditOverlay` là default khi chưa có EditCache.
- Không log pattern/content/context/secret/staged bytes/checksum nhạy cảm.
- Không biến domain error thành empty success hoặc silently bỏ qua option.
- Symbol handoff không đoán symbol, không expose stale/deleted/unresolved relation là resolved.
- Full acceptance phải phân biệt targeted, aggregate, ignored, blocked và remote evidence.

---

## 4. Symbol handoff implementation

### 4.1. Lookup contract

Khi `include_symbols=true`:

- Chỉ áp dụng cho `mode == matches`.
- Chỉ enrich match có `source == disk`.
- Giới hạn tối đa 50 matches cho một batch; vượt ngưỡng thì bỏ qua enrichment theo contract, không fail grep.
- Lookup phải project-scoped và dùng normalized relative path + line evidence.
- Batch query, không N+1 query.
- Không query index khi `include_symbols=false`, mode không phải `matches`, hoặc chỉ có overlay matches.
- Kiểm tra index version/checksum contract hiện hành trước khi gắn symbol.

### 4.2. Output contract

- Có symbol phù hợp: gắn `symbol_key` hợp lệ.
- Không có symbol hoặc lookup miss: giữ `symbol_key: null` và vẫn trả grep result.
- Ambiguous/unresolved/stale/deleted symbol: không gắn symbol.
- Overlay Modified/Created không được nhận symbol committed index nếu chưa có evidence tương ứng.
- Không trả raw database row, absolute root, internal IDs hoặc checksum nhạy cảm.

### 4.3. Handoff sang `code_read`

Tạo integration test production path:

```text
MCP code_grep(include_symbols=true)
  -> disk match + symbol_key
  -> code_read(path, symbol_key, expected_sha256)
  -> bounded symbol body
```

Assert:

- path/symbol/checksum cùng project và không crossing project.
- `code_read` nhận đúng symbol key và expected checksum.
- checksum mismatch fail closed.
- overlay match không được đọc nhầm disk symbol.
- Handoff miss không làm mất match response.

Nếu codebase chưa có production index fixture phù hợp, tạo fixture qua parser/index/worker production path; không insert live relation bằng direct SQL trong test.

---

## 5. Schema và validator matrix

Mở rộng test production qua MCP request, không chỉ gọi `valid_arguments` helper.

### 5.1. Valid cases

Kiểm tra bound stdio request với:

- `pattern` hoặc `patterns` đúng điều kiện.
- `paths`, `glob`, `iglob`, `file_type`, `type_not` arrays hợp lệ.
- Nullable array `null` và omitted.
- Nullable integer `max_depth`/`max_filesize` `null` và omitted.
- Empty/default option theo schema contract.
- Sáu `mode` và các enum `case_mode`, `sort` hợp lệ.
- Integer/string bounds đúng min/max.

### 5.2. Invalid cases

Mỗi case phải assert stable MCP error và không invoke domain scan:

- unknown property;
- wrong scalar type;
- array thay scalar hoặc scalar thay array;
- array rỗng khi `minItems=1`;
- vượt `maxItems`;
- item không phải string;
- item rỗng/quá dài;
- null cho field không nullable;
- integer ngoài range hoặc fractional number;
- enum không hợp lệ;
- `pattern` và `patterns` đồng thời;
- thiếu cả pattern/patterns với mode cần pattern;
- truyền pattern cho `files`;
- `path` và `paths` đồng thời;
- caller truyền `project_id`, `root`, absolute path override hoặc unsupported property.

Schema rejection phải xảy ra trước filesystem/index side effect. Không log raw invalid value.

---

## 6. Session, authorization và isolation matrix

### Bound/unbound

- Bound stdio session discover được `code_grep` và invoke thành công.
- Unbound stdio nhận `project_context_required` hoặc tool không được expose theo registry contract.
- Unbound HTTP không invoke được tool.
- Tool list/notification không tạo đường bypass authorization.

### Project isolation

Tạo hai project fixtures production:

- Match chỉ tồn tại ở project A.
- Session A thấy match A.
- Session B không thấy match A dù caller truyền path/name giống nhau.
- Caller không thể truyền project ID A khi session thuộc B.
- Symbol lookup và `code_read` handoff giữ cùng project boundary.
- Overlay snapshot được gọi với trusted project ID/workspace context, không lấy từ request.

### Path/security

Qua MCP path:

- traversal, absolute path, symlink-outside-root;
- `.git`, `.env*`, private key và sensitive suffix;
- hidden/ignore options không bypass denylist;
- filesystem/project errors map ổn định và không leak OS path.

---

## 7. Audit/telemetry và CodeCache regression

### Audit

Assert structured event chỉ chứa metadata bounded:

- project/session context theo policy;
- mode, pattern length/count, scope count;
- files scanned/matched, total matches, overlay hits, truncated;
- elapsed time và outcome/error category.

Không xuất hiện:

- raw pattern;
- matched text/context/file content;
- absolute root/path ngoài policy;
- credentials, staged bytes, private keys hoặc sensitive checksums.

Test success, validation failure, denied path, timeout và symbol lookup miss.

### CodeCache

- Gọi `code_grep` disk-only qua MCP không insert/evict/update `CodeCache`.
- `code_read` cache hit/miss behavior trước và sau `code_grep` không thay đổi ngoài expected independent reads.
- Không truyền `CodeCache` vào domain grep.
- Không đưa overlay content vào CodeCache.

Dùng observable cache counters/state hiện có; không dựa trên implementation detail không public nếu test boundary đã có API phù hợp.

---

## 8. Error mapping và response contract

Kiểm tra đầy đủ domain-to-MCP mapping:

- `invalid_request`;
- `invalid_pattern`;
- `invalid_glob`;
- `invalid_file_type`;
- `invalid_path`;
- `denied_path`;
- `search_timeout`;
- `project_context_required`;
- `filesystem_unavailable`;
- `internal_error`.

Assert:

- error category ổn định;
- không leak absolute path/SQL/stack trace/secret;
- response thành công giữ mode, source, dirty, stats và `truncated`;
- error không trả partial untrusted result nếu contract yêu cầu atomic failure;
- symbol lookup miss là non-fatal và giữ grep result.

---

## 9. Validation và full acceptance

### Targeted checks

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

### Full gate

- Chạy full all-target disposable-schema regression sau code change cuối cùng.
- Serial `--test-threads=1` nếu harness yêu cầu.
- Không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn.
- Cấp quyền DB tối thiểu cần thiết cho test schema; không sửa production schema.
- Ghi exact pass/fail/ignored và exit code.
- Cleanup schema/process/project fixture thuộc run.
- Không cộng các targeted run thành aggregate PASS.
- Nếu full run fail vì harness/environment, ghi **BLOCKED/FAILED**, không claim acceptance; rerun sau khi sửa nguyên nhân và ghi evidence mới.

### Acceptance criteria Revision 2

Phase 3 chỉ có thể đánh dấu COMPLETED khi:

1. Bound MCP stdio discovery và invocation pass.
2. Schema matrix valid/invalid pass qua production request path.
3. Unbound/project override/project isolation/security matrix pass.
4. Symbol handoff disk → `code_read` pass với checksum/project guard.
5. Overlay matches không gắn committed symbols sai.
6. Audit redaction pass.
7. CodeCache non-interference pass.
8. Domain errors map ổn định.
9. Full disposable all-target regression exit `0`; ignored tests tách riêng.
10. Phase 1/2 targeted regression pass.

Nếu symbol handoff chưa có evidence hoặc full aggregate chưa pass, giữ trạng thái **PARTIAL**.

---

## 10. Quy trình cập nhật report bắt buộc

Trước khi cập nhật `docs/code-grep/phase-3/report.md`:

1. Đọc report hiện tại, bao gồm Revision 1 và follow-up.
2. Tóm tắt status, completed scope, validation, failures, ignored, blocked và out-of-scope boundary.
3. So sánh evidence Revision 2 với summary; không lặp smoke test cũ như implementation mới.
4. Viết section `Revision 2 — 2026-12-09` chỉ chứa thay đổi và evidence mới.
5. Append section, giữ nguyên toàn bộ lịch sử.
6. Tách unit, MCP integration, E2E symbol handoff, full-suite, ignored và remote CI evidence.
7. Sau khi report chi tiết ổn định, cập nhật `docs/code-grep/report.md` bằng summary Phase 3 mới.
8. Không ghi COMPLETED nếu còn thiếu symbol handoff hoặc full acceptance.

---

## 11. Ranh giới Phase 4

Không làm trong Revision 2:

- `EditCache`/`EditWorkspace` production implementation.
- Workspace lifecycle, begin/commit edit session hoặc event stream.
- Atomic commit, conflict/base checksum workflow.
- CodeCache invalidation sau commit.
- Staged symbol indexing/publication.
- Thay đổi overlay semantics đã nghiệm thu Phase 2 ngoài trait/session injection cần thiết cho adapter.
