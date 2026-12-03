# ForgeRust Search-Code Continuation

Use this reference when a task changes ForgeRust search, code-index, graph, worker, watcher, CLI, or HTTP behavior after the verified release baseline.

## Required boundaries

- Read the target source, production path, and the relevant report or minimal reproduction before editing.
- Name the workstream and acceptance contract before changing code.
- Keep `project_id` bound in every query, mutation, delete, and related query.
- Use `FileService` for project-relative reads, writes, deletes, and checksum validation.
- Treat watcher event, durable job, worker claim/lease, indexing transaction, reconciliation, publication, and search/API visibility as separate stages.
- Complete a job only after the indexing transaction commits; propagate failures to failed/retry states.
- Do not return stale, ambiguous, unresolved, unsupported, or deleted evidence as current/resolved.
- Keep CLI and HTTP on `SearchRequest -> code_search::search -> SearchResponse`.
- Do not insert live relations directly in acceptance tests or remove `#[ignore]` without the complete production evidence chain.

## Workstream gates

Open subprocess relation work only with OS-level requirements and evidence for watcher event, source/test terminal jobs, process identity, authoritative `code_index_tests` row, publication, and search/API visibility.

Open failure-injection work only with an accepted test-only transaction fault seam. Verify rollback of file/index/relation/facts, no false job completion, no partial publication, and idempotent retry.

Open rename publication work only after old/new identity, event ordering, job coalescing, relation snapshots, checksum transitions, and atomic publication are specified.

Open search scalability work only with SLO/workload, representative corpus, query-plan evidence, current latency baseline, and bounded degradation contract. Cursor/cache keys must include project scope and all result-affecting filters; invalidation must follow index/publication versions.

For correctness regressions, record a minimal reproduction, project/query/input, expected and actual state, affected commit, production path, and current/stale/publication state before editing.

## Validation and evidence

Choose checks by boundary. Parser changes require format/check/full serial tests. Index/relation changes require search and worker targeted suites plus project isolation, idempotency, checksum, stale/delete, publication, and direction assertions. CLI/HTTP changes require semantic comparison through the shared domain path. Worker/watcher changes require worker tests, serial all-targets, and phase validation.

Report passed, failed, and ignored tests separately. Keep in-process, subprocess, local, and remote CI evidence separate. Local results do not prove remote CI. A baseline from an older commit does not validate a new code commit.

## Scope lock

MCP remains outside Phase 4 search-code work. Do not add speculative fault hooks, rename behavior, adapter-specific SQL, weakened guards, or unsupported capability claims merely to make a checklist green.
