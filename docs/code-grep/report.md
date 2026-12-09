# Báo cáo triển khai `code_grep`

> Ngày cập nhật: 2026-12-09  
> Kế hoạch tổng thể: [plan.md](plan.md)  
> Báo cáo chi tiết Phase 1: [phase-1/report.md](phase-1/report.md)

## Trạng thái tổng thể

| Phase | Phạm vi | Trạng thái |
| --- | --- | --- |
| Phase 1 | Security boundary, EditOverlaySource và core engine | **COMPLETED / ACCEPTED** |
| Phase 2 | Full `rg` parity trong code-grep domain | **COMPLETED / ACCEPTED** |
| Phase 3 | MCP registration, adapter và symbol handoff | **COMPLETED / ACCEPTED** |
| Phase 4 | EditCache/EditWorkspace production integration | Chưa triển khai |

**Kết luận hiện tại:** Phase 1, Phase 2 và Phase 3 của `code_grep` đã được nghiệm thu. Core engine, MCP registration/adapter, audit/telemetry và symbol handoff đã đạt acceptance; EditCache/EditWorkspace production vẫn thuộc Phase 4.

---

## Phase 1 — Kết quả nghiệm thu

### Chức năng đã hoàn thành

- Engine grep in-process dùng `ignore`, `grep-regex`, `grep-searcher` và `grep-matcher`; không gọi subprocess `rg`.
- Ba mode cốt lõi:
  - `Matches`
  - `FilesWithMatches`
  - `Files`
- Hỗ trợ regex, fixed strings, word matching, smart/sensitive/insensitive case, glob include/exclude, scope file/thư mục và context lines.
- FileService resolve root theo trusted `project_id`, canonicalize và giữ project isolation.
- Chặn absolute path, traversal, control/NUL, symlink thoát project root và canonical alias tới path nhạy cảm.
- Denylist cứng cho:
  - `.git`
  - `.env` và `.env.*`
  - `id_rsa`, `id_ed25519`, `id_ecdsa`, `id_dsa`
  - `.pem`, `.key`, `.p12`, `.pfx`, `.jks`
- Traversal no-follow; áp dụng hidden mặc định và `.gitignore`/`.ignore` theo project.
- Ignore files được đọc qua FileService, không để thư viện tự mở path ngoài root.
- Giới hạn đọc 2 MiB/file, bỏ binary có NUL trong content modes, giới hạn pattern/glob/context/result và cắt dòng UTF-8 an toàn.
- `truncated` được xác định bằng probe bounded, tránh false-positive khi vừa chạm đúng `limit` hoặc `max_per_file`.
- `SearchIgnoreCache` cache compiled ignore rules trong phạm vi một lần grep, không phải global cache và không đụng `CodeCache`.
- `EditOverlaySource`, `OverlaySnapshot`, `NoopEditOverlay` với ba trạng thái:
  - `Modified` thay nội dung disk;
  - `Created` bổ sung file chưa có trên disk;
  - `Deleted` ẩn file disk.
- `include_overlay=false` trả về view disk.
- Quét chạy trong `spawn_blocking`, deadline 5 giây và cooperative cancellation.
- Kết quả deterministic theo path, dòng và cột.
- Không nhận, đọc hoặc ghi `CodeCache`; không sửa code index/graph database; `symbol_key` vẫn `None` ở Phase 1.

### Production integration

`tests/code_grep.rs` đã kiểm tra production entrypoint `code_grep::grep`, không chỉ helper filesystem:

- Project isolation giữa hai `project_id`.
- `ProjectNotFound` và `ProjectRootMissing`.
- Traversal/absolute path và denylist `.env`/`.git/config`.
- `Modified`, `Created`, `Deleted` overlay.
- `include_overlay=false`.
- Truyền đúng `workspace_id` tới overlay.
- Đọc/ghi fixture qua FileService và cleanup theo resource do test sở hữu.

### Validation evidence

Full acceptance run cuối cùng trên schema disposable:

```text
333 passed / 0 failed / 1 ignored
exit 0
```

Các kết quả targeted:

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo test --test code_grep --no-fail-fast -- --nocapture` | **4 passed / 0 failed / 0 ignored** |
| `cargo test --lib code_grep --no-fail-fast -- --nocapture` | **16 passed / 0 failed / 0 ignored** |
| `cargo test --lib path_policy --no-fail-fast -- --nocapture` | **2 passed / 0 failed / 0 ignored** |
| `cargo test --lib --no-fail-fast -- --test-threads=1` | **103 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo clippy --lib --tests` | **PASS, exit 0**; không có warning mới trong phần code-grep |
| Full all-target regression | **333 passed / 0 failed / 1 ignored; exit 0** |

Test `graph_reconciliation::migration_up_down_and_atomic_retry` vẫn là `#[ignore]` có sẵn; không gỡ hoặc tính test này là pass.

Acceptance bổ sung:

- `mcp_http_limits::http_in_flight_limit_and_close`: **PASS** sau khi cấp quyền `LOCK TABLES` đúng prefix schema test.
- `worker_startup`: **4 passed / 0 failed** trong aggregate cuối.
- `worker_watcher`: **9 passed / 0 failed** trong aggregate cuối.
- Schema disposable và process worker test đã cleanup; worker project thật ngoài fixture không bị dừng.

### Tài liệu Phase 1

- [Phase 1 plan](phase-1/revision-1.md)
- [Revision 2](phase-1/revision-2.md)
- [Revision 3](phase-1/revision-3.md)
- [Revision 4](phase-1/revision-4.md)
- [Revision 5](phase-1/revision-5.md)
- [Phase 1 detailed report](phase-1/report.md)

---

## Phase 2 — Kết quả nghiệm thu

### Tóm tắt report Phase 2

Phase 2 đã được nghiệm thu trong phạm vi `code_grep` domain. Core engine hiện hỗ trợ đầy đủ sáu mode và các nhóm option đã cam kết trong plan; production integration và full regression đã được chạy riêng, không suy diễn từ unit test. Multiline đã được triển khai theo bounded file/search contract, không nối dữ liệu unbounded.

### Phạm vi đã hoàn tất

- Sáu mode: `matches`, `files_with_matches`, `files_without_match`, `count`, `count_matches`, `files`.
- Multi-pattern, fixed-string, line-regexp, invert-match, only-matching và occurrence/count semantics.
- Multiline, dotall, CRLF, span-to-line/column, context, cancellation và output bounds.
- Multi-root paths, overlap dedup, glob/iglob, file type/type-not, max depth và max filesize.
- Hidden/gitignore policy cho disk và overlay, trong đó hard denylist luôn thắng.
- Modified/Created/Deleted overlay precedence trên mọi mode và filter chính.
- Path/modified/none sorting, descending order, equal-mtime tie-break và limit-after-sort.
- Stats, exact-limit/one-extra truncation, UTF-8 columns và no-sensitive-metadata output.
- Mtime helper root-confined, no-follow, protected-path và checksum-guarded.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| Code-grep unit targeted | **22 passed / 0 failed / 0 ignored** |
| Code-grep integration targeted | **11 passed / 0 failed / 0 ignored** |
| `cargo check --all-targets` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo clippy --lib --tests` | **PASS**; chỉ còn warning cũ ngoài thay đổi |
| Full disposable-schema regression | **230 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới, chạy serial, không kế thừa `FORGERUST_CONFIG_FILE` ngoài ý muốn và cleanup thành công. Test ignored được giữ nguyên và báo cáo riêng.

### Trạng thái

**COMPLETED / ACCEPTED — Phase 2 trong phạm vi code-grep domain.** MCP/CLI/API, EditCache/EditWorkspace và `code_read` overlay vẫn thuộc phase khác.

---

## Phase 3 — Kết quả nghiệm thu

### Tóm tắt report Phase 3

Phase 3 đã hoàn tất MCP/server integration trong phạm vi bound stdio. `code_grep` đã được đăng ký qua registry/persistence, dispatch qua trusted `Session.project_id`, có schema/validator bounded, error mapping ổn định, audit redaction, CodeCache non-interference và symbol handoff disk → `code_read` với checksum/project guard.

### Phạm vi đã hoàn tất

- MCP descriptor, builtin registry, persistence projection và handler allowlist.
- Bound stdio discovery/dispatch; caller không thể truyền project/root override.
- Validator cho arrays, nullable unions, enum, string/integer ranges và mutual exclusion.
- Domain-to-MCP error mapping không leak absolute path, content, secret hoặc stack trace.
- Project isolation, denylist, unbound/HTTP exclusion và overlay injection `NoopEditOverlay`.
- `include_symbols` batch lookup bounded tối đa 50 disk matches, checksum/path/line scoped.
- E2E `code_grep -> code_read`; overlay match không gắn committed symbol sai.
- Structured audit bounded và redacted raw pattern/content/context.
- Observable CodeCache test chứng minh grep không insert/evict/update cache hoặc lưu overlay bytes.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| MCP server unit tests | **12 passed / 0 failed / 0 ignored** |
| MCP stdio production | **6 passed / 0 failed / 0 ignored** |
| MCP HTTP compatibility | **1 passed / 0 failed / 0 ignored** |
| Code-grep integration | **11 passed / 0 failed / 0 ignored** |
| Code-read/cache integration | **11 passed / 0 failed / 0 ignored** |
| `cargo fmt --all --check` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo clippy --lib --tests` | **PASS**; chỉ còn warning hiện hữu ngoài phạm vi thay đổi |
| Full disposable all-target regression | **351 passed / 0 failed / 1 ignored, exit 0** |

Full run dùng schema disposable mới, chạy serial, không kế thừa `FORGERUST_CONFIG_FILE`, cleanup thành công và giữ test ignored riêng. Targeted harness log ghi nhận 112 pass / 0 fail / 0 ignored.

### Trạng thái

**COMPLETED / ACCEPTED — Phase 3 đã đạt Definition of Done trong phạm vi MCP bound stdio và code-grep integration.** EditCache/EditWorkspace production lifecycle vẫn thuộc Phase 4.

---

## Ranh giới chưa triển khai

### Phase 4 — EditCache production integration

Chưa triển khai:

- `EditCache`/`EditWorkspace` thật;
- snapshot overlay production theo `(project_id, workspace_id, normalized_relative_path)`;
- lifecycle modified/created/deleted từ edit session;
- conflict/base checksum handling trong production edit workflow.

---

## Invariants phải giữ ở các phase sau

1. `project_id` phải đến từ trusted session/context, không nhận root hoặc project override tùy ý từ tool caller.
2. Mọi path phải đi qua FileService/path policy và bị giới hạn trong project root.
3. Denylist secret/VCS là denylist cứng, không bị bypass bởi hidden/glob/ignore options.
4. `code_grep` không được nhận hoặc sử dụng `CodeCache` cho disk scan.
5. Overlay phải được ưu tiên trước disk và không được làm lộ file `Deleted`.
6. Mọi output phải bounded, deterministic và timeout/cancellation-aware.
7. Không chuyển trạng thái Phase sau thành hoàn thành chỉ dựa trên unit fixture; phải có production-path evidence tương ứng.
8. Test `#[ignore]` phải được báo cáo riêng và không được tính là pass.

---

## Kết luận

`code_grep` đã hoàn tất và nghiệm thu **Phase 1, Phase 2 và Phase 3**. Core engine, security boundary, full `rg`-like contract, MCP integration, audit/telemetry, symbol handoff, production integration và full regression đều đạt trong phạm vi đã định nghĩa.

Bước tiếp theo hợp lệ là triển khai **Phase 4 — EditCache/EditWorkspace production integration**. Phase 4 phải giữ nguyên các boundary đã nghiệm thu và không đưa staged content vào `CodeCache` hoặc committed `code_search` index.
