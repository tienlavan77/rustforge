# Báo cáo triển khai `code_grep`

> Ngày cập nhật: 2026-12-11  
> Kế hoạch tổng thể: [plan.md](plan.md)  
> Báo cáo chi tiết Phase 1: [phase-1/report.md](phase-1/report.md)  
> Báo cáo chi tiết Phase 4: [phase-4/report.md](phase-4/report.md)

## Trạng thái tổng thể

| Phase | Phạm vi | Trạng thái |
| --- | --- | --- |
| Phase 1 | Security boundary, EditOverlaySource và core engine | **COMPLETED / ACCEPTED** |
| Phase 2 | Full `rg` parity trong code-grep domain | **COMPLETED / ACCEPTED** |
| Phase 3 | MCP registration, adapter và symbol handoff | **COMPLETED / ACCEPTED** |
| Phase 4 | EditWorkspace, durable FileService journal, queue/worker/publication và remote CI | **COMPLETED / ACCEPTED** |

**Kết luận hiện tại:** Phase 1, Phase 2, Phase 3 và Phase 4 của `code_grep` đã được nghiệm thu trong phạm vi đã định nghĩa. Phase 4 đã hoàn tất EditWorkspace production, durable FileService journal/recovery, queue/worker/publication gate và remote CI exact-SHA; test ignored và strict clippy diagnostic vẫn được ghi riêng, không được tính là pass.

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

## Phase 4 — Kết quả nghiệm thu

### Tóm tắt report Phase 4

Phase 4 đã hoàn tất production integration cho EditWorkspace trong phạm vi project-bound trusted session. Implementation giữ staged bytes trong immutable in-memory overlay cho tới durable commit, không đưa staged content vào `CodeCache` hoặc committed `code_search` index. Durable FileService journal bảo vệ multi-file publish/recovery; queue receipt, worker claim, indexing/publication và acknowledgement được giữ thành các mốc riêng.

### Phạm vi đã hoàn tất

- Project-scoped `EditWorkspace` với Modified/Created/Deleted entries, immutable snapshot và generation CAS.
- Bounded `write_file`, `edit_file`, `delete_file`, `apply_patch`, `edit_diff`, `edit_commit`, `edit_discard` và lifecycle binding.
- Path normalization, root confinement, hard denylist, quota, checksum/inode evidence và fail-closed conflict handling.
- Durable FileService journal với Prepared/Publishing/Committed/RolledBack/RecoveryRequired, bounded preimage, fsync/durability marker, restart recovery và retention guard.
- Multi-file commit qua durable transaction boundary; external revision và unknown bytes không bị overwrite.
- CodeCache invalidation sau durable commit; durable receipt/queue identity theo project, transaction, path, event và checksum.
- Worker startup resume, index transaction, reconciliation/publication và per-path acknowledgement; queue completion không bị coi là publication hoặc acknowledgement tự động.
- `code_grep` overlay precedence và `code_read` staged-symbol fail-closed semantics được giữ nguyên; MCP không nhận caller `project_id`, root, workspace ID hoặc transaction ID override.
- Search API/benchmark fixtures tạo và dọn project roots qua FileService; lifecycle subprocess truyền JWT configuration qua trusted prefixed environment.
- Phase 4 remote workflow riêng chạy serial validation, MariaDB service, redacted diagnostics và full all-target gate.

### Validation evidence

| Kiểm tra | Kết quả |
| --- | --- |
| `cargo fmt --all --check` | **PASS** |
| `cargo check --all-targets` | **PASS** |
| `git diff --check` | **PASS** |
| `cargo clippy --lib --tests` | **PASS, exit 0**; strict `-D warnings` vẫn có diagnostics repository-wide và không được gọi là PASS |
| `workspace_transaction` | **9 passed / 0 failed** |
| Regression targets | **24 passed / 0 failed**: `mcp_cli_tools_local_mutation`, `projects_api`, `search_api`, `search_benchmark` |
| Phase 4 targeted targets | **48 passed / 0 failed**: `code_grep`, `mcp_stdio`, `edit_workspace`, `worker_watcher`, `search_code` |
| Full serial all-target | **exit 0**, không failed; `graph_reconciliation::migration_up_down_and_atomic_retry` ignored riêng |
| Fresh owned-disposable MariaDB | **PASS**, schema tạo/migrate/drop thành công, `schema_drop_exit=0` |
| Remote Phase 4 workflow | **PASS**, exact SHA `05217372331070819250c64b727f190a0bb1eb71`, run [48700408441](https://github.com/tienlavan77/rustforge/actions/runs/48700408441) |

### Remote CI evidence

Workflow `ForgeRust Phase 4 Edit Workspace and Publication Gate` hoàn tất `success` trên exact validated SHA. Remote job đã xác nhận MariaDB 11.8 readiness, Phase 4 serial gates, bốn regression targets, toàn bộ targeted suites và full all-target command. Failure diagnostics có redaction; run không phát hành credential, JWT, staged bytes hoặc raw sensitive response.

Giới hạn được ghi rõ:

- MariaDB remote dùng service database isolated theo job, không tạo schema thứ hai trong cùng job.
- Strict clippy `-- -D warnings` nằm ngoài ordinary CI policy và vẫn là diagnostic failure repository-wide.
- Một test migration vẫn `#[ignore]` vì yêu cầu `R6_ISOLATED_DATABASE_URL`, không tính là pass.

### Trạng thái

**COMPLETED / ACCEPTED — Phase 4** trong phạm vi EditWorkspace production, durable journal/recovery, queue/worker/publication, search integration và remote CI exact-SHA đã được kiểm thử. Các test ignored, strict clippy diagnostic và giới hạn remote database isolation vẫn được ghi riêng, không làm sai lệch acceptance.

---

## Ranh giới chưa triển khai

Các hạng mục ngoài phạm vi nghiệm thu Phase 4 này:

- `file_read` range/content MCP workstream riêng;
- mở rộng `code_read` thành range/file reader — MCP vẫn symbol-only;
- OS-wide atomic multi-file visibility đối với external readers/writers không hợp tác với FileService;
- strict repository-wide `cargo clippy -- -D warnings` cleanup ngoài ordinary CI policy;
- các test `#[ignore]` yêu cầu môi trường/secret/database riêng chưa được enable.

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

`code_grep` đã hoàn tất và nghiệm thu **Phase 1, Phase 2, Phase 3 và Phase 4** trong phạm vi đã định nghĩa. Core engine, security boundary, full `rg`-like contract, MCP integration, audit/telemetry, symbol handoff, EditWorkspace production lifecycle, durable journal/recovery, queue/worker/publication, search integration và remote CI exact-SHA đều đã có evidence acceptance.

Phase 4 vẫn giữ các giới hạn được ghi rõ: test `#[ignore]` không tính là pass, strict repository-wide clippy là diagnostic ngoài ordinary CI policy, và remote MariaDB dùng service database isolated theo job thay vì schema thứ hai trong cùng job. Các giới hạn này không được mô tả sai thành capability đã được chứng minh.
