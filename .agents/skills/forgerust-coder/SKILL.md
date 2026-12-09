---
name: forgerust-coder
description: ForgeRust coding conventions for Rust backend, workers, repositories, CLI, API handlers, tests, and evidence-backed code-index changes. Use when creating or modifying ForgeRust code; requires bilingual documentation, project-scoped data access, transactional worker behavior, and targeted validation.
---

# ForgeRust Coder

Use this skill when creating or modifying ForgeRust code, including Rust modules, repositories, services, handlers, CLI commands, workers, parsers, migrations, and tests.

## Required workflow

1. Read the target file and nearby production path before editing.
2. Identify the boundary being changed:
   - filesystem/FileService;
   - project authorization and `project_id` scope;
   - database transaction;
   - worker job/lease/retry;
   - parser/index evidence;
   - graph publication/search;
   - CLI/HTTP adapter.
3. Preserve the invariants in `references/forgerust-invariants.md`.
4. Add or update the bilingual file summary before imports for code files.
5. Add or update a concise bilingual documentation comment immediately before every named function touched or introduced.
6. Implement the smallest production-path change; do not bypass a boundary in acceptance tests.
7. Run targeted validation, then the broader checks required by the change.
8. Review the diff for missing documentation, scope leaks, stale evidence, swallowed errors, and unsupported claims.
9. Before writing or updating any report, read the existing `report.md` and summarize its current status, completed work, open gaps, validation evidence, and limitations.
10. Write the new report section only after that summary, then append the new evidence/status to the existing `report.md` without deleting or rewriting prior revision history.

## Reporting rules

Before every report update, follow this order:

1. Read the current `report.md` for the relevant phase or workstream.
2. Summarize the existing report explicitly: current status, implemented scope, validation results, remaining gaps, known failures, ignored tests, and limitations.
3. Compare the new work against that summary; do not repeat completed work as if it were new and do not claim a gap is closed without fresh evidence.
4. Write a new dated/revisioned section containing only the new changes, exact validation evidence, pass/fail/ignored counts, remaining gaps, and acceptance status.
5. Append that section to the existing `report.md`; preserve all previous sections and historical evidence.
6. If the report file does not exist, state that fact and create the report with an initial status section rather than implying prior history.
7. Never mark a phase `COMPLETED` from targeted tests alone when the report requires production integration, full regression, remote CI, or other acceptance evidence.
8. Keep local, integration, full-suite, ignored, and remote-CI evidence separate; do not aggregate separate runs into a synthetic PASS.

Report wording must distinguish:

- **Completed:** backed by the required evidence for that phase.
- **Partial:** implementation or acceptance remains incomplete.
- **Blocked:** validation could not run because of an external prerequisite.
- **Out of scope:** intentionally deferred to a later phase.

## Documentation rules

Every new or modified code file must begin with a concise summary of its responsibility.

Rust files use module documentation before imports:

```rust
//! Project service: validates project operations and coordinates persistence.
//! Service project: kiểm tra nghiệp vụ project và điều phối việc lưu dữ liệu.
```

Every named function, method, handler, helper, async function, and test touched or introduced needs an adjacent bilingual documentation comment:

```rust
/// Create a project after validating its metadata.
/// Tạo project sau khi kiểm tra metadata.
/// Preserves root confinement and persists the project atomically.
/// Giữ giới hạn root và lưu project theo transaction nguyên tử.
```

Comments must describe behavior and invariants, not repeat obvious syntax. Update them when behavior changes. Do not add comments that make JSON or another strict non-comment format invalid.

## ForgeRust-specific rules

- **Code search is the primary tool throughout the task:** Before locating or
  answering a code question, and again whenever the task moves to a new symbol,
  file, caller, callee, relation, or test, call the project-bound MCP
  `code_search` tool. Do not treat search as a one-time startup step. Tìm code
  xuyên suốt: trước khi định vị/trả lời và mỗi khi chuyển symbol, file, caller,
  callee, relation hoặc test mới, phải gọi MCP `code_search`.
- **Search then code_read:** Treat `code_search` results as candidate locations
  only. For each relevant result, call `code_read` with `path`,
  `start_line`, `end_line`, and `sha256` from the result to read the actual
  bounded source excerpt. After edits, repeat `code_search -> code_read` to
  verify the changed symbol, checksum, callers and tests. Kết quả search chỉ là
  vị trí ứng viên; phải dùng `code_read` để đọc source thật và kiểm tra checksum.
- **Standard agent loop:**
  ```text
  code_search -> code_read -> understand/change ->
  code_search -> code_read -> validate
  ```
  Use direct `Read`/`rg` only for exact lines already located and verified or
  for non-indexed docs/config; record any fallback. Không dùng `rg`/`grep` như
  công cụ navigation chính khi MCP tools còn khả dụng.
- **Unavailable-tool fallback:** If the bound MCP session does not expose
  `code_search`, state that limitation in the work report and use the smallest
  scoped fallback (`rg`/direct inspection) only for discovery. Never claim the
  MCP search requirement was satisfied, and still apply FileService/checksum
  verification before mutation. Nếu phiên MCP không có `code_search`, phải ghi
  rõ giới hạn đó trong báo cáo và chỉ dùng fallback hẹp để tìm vị trí; không
  được tuyên bố đã đáp ứng MCP search, đồng thời vẫn phải xác minh qua
  FileService/checksum trước mutation.
- Use actual repository, parser, index, and database evidence; never infer graph relationships from names alone.
- Bind `project_id` in seed queries, relation queries, updates, deletes, and related queries.
- Read and write project files through `FileService`; do not bypass root confinement in tests or production code.
- Treat watcher enqueue, job creation, worker indexing, reconciliation, and graph publication as separate stages.
- Complete a worker job only after the indexing transaction commits; propagate errors to failed/retry states.
- Preserve checksum, index-version, graph-version, and publication guards.
- Never return stale, ambiguous, unresolved, unsupported, or deleted relations as resolved/current.
- Do not create a live relation with direct SQL in a test. Exercise the production parser/index/worker path.
- Keep CLI and HTTP adapters on the shared `SearchRequest -> code_search::search -> SearchResponse` path; do not add adapter-specific SQL.
- Do not remove `#[ignore]` merely to make an incomplete capability look green.
- Do not add MCP changes in this skill's Phase 4 work; MCP has a separate plan.

## Validation

Choose checks based on the changed boundary. At minimum for Rust code:

```bash
cargo fmt --check
cargo check --all-targets
```

For search/index/worker changes, also run the relevant targeted tests:

```bash
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Report passed, failed, and ignored tests separately. Local validation is not remote CI evidence; report the exact remote SHA/run when remote evidence is required.

Read the detailed rules before changing integrity-sensitive code:

- `references/forgerust-invariants.md`
- `references/review-rubric.md`
- `references/search-code-continuation.md` for post-release search/index/graph/worker work.
