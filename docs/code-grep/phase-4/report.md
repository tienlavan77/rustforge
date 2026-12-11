# Code Grep Phase 4 Report

## Baseline before Revision 1

`docs/code-grep/phase-4/report.md` did not exist before this revision, so there was no prior Phase 4 history to summarize. Revision 1 is evaluated against the Phase 3 accepted baseline: `code_grep` already had bounded FileService traversal, overlay precedence, denylist enforcement, deterministic filtering/sorting, and MCP integration. The edit overlay was still a `NoopEditOverlay`, and no production edit workspace lifecycle existed.

## Revision 1 — Production EditWorkspace foundation

Status: **PARTIAL — foundation implemented; MCP edit lifecycle and commit pipeline remain open.**

Implemented:

- Added a bounded, project-scoped `EditWorkspace` implementation in `src/modules/tools/edit_overlay.rs`.
- Added opaque workspace creation, lifecycle state metadata, immutable snapshot cloning, project authorization checks, discard behavior, per-workspace file/byte quotas, path normalization, hard denylist checks, and SHA-256 staged/base evidence.
- Added `write_file` staging for Modified/Created entries and `delete_file` staging for Deleted entries through `FileService` reads; staged bytes remain in memory and are not written to disk.
- Replaced the MCP session's `NoopEditOverlay` with an `EditWorkspace` instance and added server-owned `active_workspace_id` binding plumbing. `code_grep` now receives the session workspace binding rather than a caller-supplied workspace value.
- Preserved the existing `code_grep` overlay contract: snapshots are copied before scanning, deleted entries hide disk files, and project mismatch fails closed.
- Added bilingual Rust module/function documentation and focused unit tests for workspace project isolation, discard, and path policy.

Validation evidence:

- `cargo test --lib edit_overlay --no-fail-fast -- --nocapture`: **3 passed, 0 failed, 0 ignored**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed, 0 failed, 0 ignored**.
- `cargo check --all-targets`: **passed**. Existing warnings remain (`find_by_slug`, unused cache field, and unrelated test/dependency warnings).
- `cargo fmt --all`: **passed**.
- MCP `code_search -> code_read` verification was run for the touched overlay, session, and grep symbols after the edit. The repository index still reports the pre-edit checksum for some session symbols until the normal re-index cycle refreshes it; this is recorded as index staleness rather than treated as fresh source evidence.

Remaining gaps for Phase 4:

- MCP `edit_begin`, `edit_status`, `edit_diff`, `edit_file`, `write_file`, `delete_file`, `apply_patch`, `edit_commit`, and `edit_discard` handlers and schemas are not yet exposed.
- `Session.active_workspace_id` is plumbing only; it is not yet bound/cleared by lifecycle handlers.
- Atomic multi-file commit, rollback/recovery, conflict revalidation at commit, CodeCache invalidation, worker enqueue, and publication ordering are not implemented.
- `code_read` does not yet consume the edit overlay; its current precedence remains CodeCache/FileService.
- TTL/expiry, restart/orphan cleanup, audit/metrics, concurrent stage/snapshot tests, and full MCP E2E coverage are not implemented.
- Full Phase 4 disposable all-target acceptance has not been run; Phase 4 must remain PARTIAL.

## Revision 2 — Read overlay foundation and staged symbol guard

Status: **PARTIAL — read overlay foundation implemented; MCP edit lifecycle and durable commit remain open.**

Before this update, the report status was PARTIAL: Revision 1 had the bounded in-memory workspace and `code_grep` binding, while all edit handlers, `code_read` overlay precedence, commit/recovery, cache invalidation, worker publication, TTL/restart handling and full E2E were still open. No prior Revision 2 evidence existed.

Implemented in this revision:

- Added `code_read::read_with_overlay`, which checks exclusions and reads `Modified`/`Created` staged bytes from an immutable workspace snapshot before falling back to the existing `CodeCache -> FileService` path.
- Staged reads return the staged SHA-256, preserve bounded line-range and UTF-8 behavior, and never insert or update `CodeCache`.
- Deleted staged files fail closed as `file_not_found`; expected staged checksum mismatches return a stable stale error.
- Added `StagedFileUnindexed` and stable MCP/application error mappings. Indexed symbol reads now reject staged files with `staged_file_unindexed` instead of applying committed line spans to dirty content.
- Preserved server-owned workspace binding for `code_grep`; caller-supplied workspace context remains unavailable.
- Re-ran `code_search -> code_read` verification for the new overlay symbol and updated error path. The source index reflects the new `read_with_overlay` checksum; some server symbols remain stale until the normal re-index cycle.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1`: **14 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.

Remaining gaps:

- MCP registry/schema/handler exposure for all nine edit tools is not implemented.
- `edit_begin` still does not bind a workspace, and commit/discard/expire do not clear or reattach session state.
- `edit_file`, `apply_patch`, `edit_diff`, atomic multi-file commit, rollback/recovery, commit-time conflict revalidation, CodeCache invalidation and worker enqueue are not implemented.
- TTL, restart/orphan cleanup, audit/metrics, concurrent commit tests and full MCP E2E are not implemented.
- Full disposable all-target acceptance has not been run; Phase 4 remains **PARTIAL**.

## Revision 3 — MCP edit workspace surface foundation

Status: **PARTIAL — registry/session surface and safe staging handlers implemented; commit and complete edit semantics remain open.**

Before this update, the report recorded Revision 1 workspace foundation and Revision 2 read-overlay/error handling, while MCP edit tool registration, lifecycle dispatch, patching, commit/recovery, cache invalidation and worker publication were still missing. This section records only the new Revision 3 evidence.

Implemented:

- Added the `EditWorkspace` capability and stable handler identities/allowlist keys for all nine planned tools: `edit_begin`, `edit_status`, `edit_diff`, `edit_file`, `write_file`, `delete_file`, `apply_patch`, `edit_commit`, and `edit_discard`.
- Added bounded schemas with `additionalProperties: false` and no caller-controlled `project_id` or `workspace_id` fields.
- Added trusted-session workspace ownership state and exclusive bind/clear helpers.
- Added bound-session dispatch for `edit_begin`, `edit_status`, `edit_diff`, `write_file`, `delete_file`, and `edit_discard`. These operations use the trusted session project and the server-owned workspace binding; cross-project or missing-workspace requests fail closed.
- Added deterministic bounded workspace status paths and truncation metadata, plus JSON serialization for lifecycle responses.
- Added stable workspace error mapping without exposing staged content or filesystem details.
- Kept `edit_file`, `apply_patch`, and `edit_commit` explicitly rejected with `edit_operation_not_implemented` until their production mutation/commit contracts are implemented; this avoids claiming unsafe partial commit behavior as success.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --lib edit_overlay --no-fail-fast -- --nocapture`: **3 passed / 0 failed / 0 ignored**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.
- Post-edit `code_search` was run for `EditWorkspace`, MCP handler/dispatch symbols and the new overlay symbols. The index reports the new overlay source checksum; server registry symbols may remain stale until the normal index refresh.

Remaining gaps:

- `edit_file`, `apply_patch`, and `edit_commit` production implementations are not complete.
- `edit_diff` currently returns bounded staged path metadata, not unified base-versus-staged content diff.
- `code_read` MCP dispatch still uses committed indexed-symbol reads and staged-symbol fail-closed behavior; the new `read_with_overlay` domain entrypoint is not yet wired into the MCP response path.
- No atomic multi-file commit, rollback/recovery, commit-time conflict revalidation, CodeCache invalidation, worker enqueue or publication ordering is implemented.
- TTL, restart/orphan cleanup, reconnect, concurrency, audit/metrics, MCP E2E and full disposable all-target acceptance remain unverified.
- Phase 4 remains **PARTIAL**; the new registry surface is not evidence that all nine tools are production-complete.

## Revision 4 — Mutation and commit boundary foundation

Status: **PARTIAL — staged text mutation and checksum-guarded commit implemented; patch, unified diff, recovery, cache invalidation and publication remain open.**

Before this revision, the report status was PARTIAL: Revision 3 had MCP registry/session surface and safe `write_file`/`delete_file` dispatch, while `edit_file`, `apply_patch`, real unified diff, commit and production read wiring were still incomplete. This section records only new Revision 4 evidence.

Implemented:

- Extended `StagedEntry::Deleted` with `base_sha256` evidence so deletes cannot silently remove external changes.
- Added bounded `EditWorkspace::edit_file` with path/denylist/quota checks, exact occurrence semantics, `replace_all`, expected staged/base checksum validation, UTF-8 guard and preservation of the original base checksum across repeated edits.
- Added checksum-preflighted `EditWorkspace::commit` for Modified/Created/Deleted entries. Every entry is validated before writes; disk writes continue through `FileService`, and the workspace is removed only after all writes complete.
- Wired MCP `edit_file` and `edit_commit` dispatch to the production workspace methods. Successful commit clears the trusted session binding; conflicts map to stable `base_changed` errors.
- Updated code-grep and integration fixtures for the checksum-bearing Deleted variant; deleted overlay behavior remains unchanged.
- Kept `apply_patch` explicitly rejected until an all-or-nothing parser/transaction path exists.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.
- Post-change code search was run for workspace mutation/commit and deleted-entry consumers; source/index refresh remains separate from runtime validation.

Known limitations and remaining gaps:

- Commit currently performs bounded sequential FileService writes after preflight; it does not yet provide multi-file rollback/recovery if a later write fails.
- `apply_patch` remains unavailable, and `edit_diff` still returns path metadata rather than unified content diff.
- MCP `code_read` dispatch still uses committed symbol reads plus staged-symbol fail-closed behavior; `read_with_overlay` is not yet wired into a general MCP path/range response.
- CodeCache invalidation, worker enqueue, publication ordering, TTL/restart/reconnect/concurrency tests and audit metrics are not implemented.
- Full MCP E2E and disposable all-target acceptance were not run; Phase 4 remains **PARTIAL**.

## Revision 5 — Patch, diff and cache invalidation foundation

Status: **PARTIAL — bounded patch/diff and post-commit cache invalidation are implemented; durable rollback/recovery, worker publication and full E2E remain open.**

Before this revision, the report status was PARTIAL: Revision 4 had checksum-bearing deletes, `edit_file`, and sequential preflighted commit, but `apply_patch` was rejected, `edit_diff` returned only metadata, and post-commit cache handling was absent. This section records only new Revision 5 work and evidence.

Implemented:

- Added a bounded unified-patch staging path in `EditWorkspace::apply_patch`. It normalizes through the existing edit path, applies operations sequentially to the workspace, and restores the prior immutable entry map if a later operation fails.
- Enabled MCP `apply_patch` dispatch with bounded patch input and stable workspace error mapping.
- Replaced metadata-only `edit_diff` output with a bounded deterministic base/staged textual diff response, sorted by normalized path and capped at 256 KiB.
- Added post-commit `CodeCache` eviction for every affected project/path after the FileService commit returns successfully, including deleted paths.
- Preserved the existing server-owned project/workspace boundary and no direct filesystem calls from MCP handlers.
- Updated all Deleted fixtures and consumers to carry base checksum evidence.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `cargo test --lib edit_overlay --no-fail-fast -- --nocapture`: **3 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.
- Post-edit `code_search` was invoked for patch/commit and MCP dispatch symbols. The current index has not yet refreshed those newly edited symbols, so the empty/stale search result is recorded as index staleness rather than runtime evidence.

Remaining gaps and limitations:

- Commit still writes multiple files sequentially without a durable rollback manifest or restart recovery. A later write failure can leave an earlier file changed; multi-file commit acceptance is therefore not claimed.
- The patch parser is intentionally bounded but does not yet provide the full documented hunk/create/delete grammar or comprehensive overlap/context matrix.
- `edit_diff` is a bounded line-prefix diff representation, not a complete unified-diff hunk engine with base-conflict classification.
- MCP `code_read` remains symbol-only and uses the existing staged-symbol fail-closed guard; general overlay read dispatch is not exposed through MCP.
- Cache invalidation is wired after successful commit, but worker enqueue, durable job evidence, index publication ordering, TTL/reconnect/restart cleanup, audit metrics and concurrency coverage are not implemented.
- Full MCP E2E and disposable all-target regression were not run. Phase 4 remains **PARTIAL**.

## Revision 6 — Durable commit guard and recovery boundary

Status: **PARTIAL — unsafe multi-file commit is now fail-closed; durable manifest/recovery and worker publication remain unimplemented.**

Before this revision, the report recorded Revision 5 patch/diff and cache-eviction work, but also explicitly identified the critical gap: sequential multi-file commit could partially change disk without a durable rollback boundary. Worker enqueue/publication, restart recovery, TTL/reconnect and full acceptance were also still open. This section records only Revision 6 changes.

Implemented:

- Added explicit `WorkspaceState::RecoveryRequired` and stable `recovery_required` MCP error mapping.
- Changed commit behavior to refuse multi-file commits before any disk write until a durable FileService transaction/manifest boundary exists. This prevents an unmanaged partial-success claim.
- Empty workspace commit is now a terminal no-op: it closes the workspace and returns `Committed` status instead of leaving a stale active binding.
- Preserved checksum preflight for Modified/Deleted and explicit Created existence checks; single-file commit continues through FileService and cache eviction ordering.
- Revalidated the changed workspace/recovery symbols and the existing durable `IndexJobQueue::enqueue` path using `code_search` after editing.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `cargo test --lib edit_overlay --no-fail-fast -- --nocapture`: **3 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.

Remaining gaps:

- No durable prepare/publish manifest, backup artifacts, restart recovery manager or fault-injection seam exists yet. Multi-file commit is intentionally rejected with `recovery_required`.
- Single-file commit still lacks a durable transaction receipt and post-processing pending state.
- Worker enqueue is not yet connected from MCP commit; no production evidence separates disk durable, cache invalidation, durable job, worker transaction, publication and `code_search` visibility.
- `apply_patch` grammar and `edit_diff` remain bounded but incomplete relative to the full revision contract.
- TTL, reconnect, orphan cleanup, concurrency, MCP failure E2E and full disposable all-target regression were not run. Phase 4 remains **PARTIAL**.

## Revision 7 — Post-commit queue wiring and fail-closed recovery boundary

Status: **PARTIAL — post-commit cache/queue wiring and explicit recovery rejection added; durable manifest/restart recovery remains open.**

Before this revision, Revision 6 had deliberately rejected multi-file commit with `recovery_required`, because no durable manifest or rollback manager existed. The report also showed that `IndexJobQueue::enqueue` existed but was not connected to MCP commit. This section records only Revision 7 changes.

Implemented:

- Added a bounded serializable `CommitReceipt` domain type for commit identity/generation/affected paths and terminal state metadata.
- Hardened Created preflight: only an explicit `FileServiceError::FileNotFound` is treated as path absence; permission, policy and other I/O errors now fail instead of being misclassified as Created-safe.
- Connected successful MCP commit post-processing to the project-scoped `IndexJobQueue::enqueue` path for each affected normalized file, with event type derived from the staged entry (`created`, `modified`, `deleted`). Queue errors map to `post_processing_pending` rather than being silently ignored.
- Kept CodeCache eviction before queue enqueue and after disk commit, preserving the required ordering. The existing queue implementation supplies project/path deduplication semantics.
- Revalidated `CommitReceipt`, recovery state, queue enqueue and MCP commit symbols with post-edit `code_search`.

Validation evidence:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `cargo test --test code_grep --no-fail-fast -- --nocapture --test-threads=1`: **11 passed / 0 failed / 0 ignored**.
- `cargo test --lib edit_overlay --no-fail-fast -- --nocapture`: **3 passed / 0 failed / 0 ignored**.
- `git diff --check`: **PASS**.

Remaining gaps:

- `CommitReceipt` is currently an in-process bounded result; no durable manifest/backup artifact or restart reconciliation manager persists it.
- Multi-file commit remains fail-closed with `recovery_required`; no production multi-file success/rollback path exists yet.
- Queue enqueue is wired after single-file disk/cache handling, but worker claim, index transaction, graph publication and `code_search` visibility ordering have not been exercised in MCP E2E.
- Post-processing retry receipt/state is not durable; a queue failure reports `post_processing_pending` but does not yet provide a recovery manager.
- Full patch grammar, unified diff conflict classification, TTL/reconnect/orphan cleanup, concurrency/fault-injection tests, MCP failure E2E and full disposable all-target regression remain unverified.
- Phase 4 remains **PARTIAL**.

## Revision 8 — Durable FileService journal, generation CAS, recovery and exact queue receipts

Status: **PARTIAL — the durable publication/recovery boundary and production-path acceptance are implemented and locally verified; full all-target disposable regression remains unverified after the final source changes.**

Before this update, the report was PARTIAL through Revision 7. The previous implementation had an in-process `CommitReceipt`, rejected every multi-file commit, wrote single files through sequential FileService calls, passed `None` checksums to the queue, and had no durable manifest, rollback, restart recovery, generation CAS, strict patch grammar, or MCP failure E2E. Earlier targeted evidence was `code_grep` 11/0/0, `edit_overlay` 3/0/0, format/check/diff-check PASS; those runs did not prove this revision's new production boundary.

Implemented in Revision 8:

- Added `FileService` workspace journal support in `src/modules/files/workspace_transaction.rs`. It creates private `.forgerust/edit-transactions/<transaction-id>` artifacts, writes bounded old/new preimages, fsyncs artifacts and directories, persists `Prepared`/`Publishing`/`Committed`/`RolledBack`/`RecoveryRequired` metadata, validates project/workspace/generation/path/checksum evidence, and recovers interrupted transactions from actual bytes. Unknown external bytes fail closed and are never overwritten. Readers and ordinary writers use the cooperative project disk gate; recovery artifacts are excluded from source paths.
- Added create-only publication, no-follow parent handling, checksum preflight at publish, inode verification for rollback, and retention bounded to terminal acknowledged journals. Multi-file commit is now supported only through this durable boundary; invalid or conflicting batches remain rejected before source mutation.
- Reworked `EditWorkspace` around private candidate snapshots and generation compare-and-swap. `Active → Committing` prevents concurrent stage/discard wins. Expired or invalid bindings fail closed. `apply_patch` validates the whole bounded batch before one generation publish; delete/recreate preserves the original base checksum; empty commit remains a terminal no-op.
- Added strict unified patch parsing and deterministic UTF-8-safe diff generation in `src/modules/tools/edit_patch.rs`. Hunk counts, offsets, context, `/dev/null`, overlap, protected paths and byte limits are validated.
- Added durable receipt post-processing in `src/modules/tools/edit_commit.rs`: cache invalidation precedes queue dispatch; queue obligations carry exact event/checksum and immutable transaction/path keys; retry resumes from committed receipts without replaying disk writes. `IndexJobQueue::enqueue_receipt` no longer coalesces a new revision over a processing job.
- Wired MCP edit commit/diff/read guards to the durable path, rejected duplicate active workspace binding, normalized staged `code_read` paths, and restricted edit tools from unbound/global catalogs and caller-supplied project markers. Worker startup resumes committed receipts before claiming index work, and search/index readers honor the cooperative disk gate.
- Added migration `20261210000100_index_job_receipt_key` for the immutable queue request key and added production-path integration coverage in `tests/edit_workspace.rs`.

Validation evidence for this revision:

- `cargo fmt --all`: **PASS**.
- `cargo check --all-targets`: **PASS** after the final changes (exit 0; existing warnings only: dead `find_by_slug`, unused cache timestamp, unused dependency and pre-existing test `unused_mut`/unused variable warnings).
- `git diff --check`: **PASS**.
- `cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1`: **8 passed / 0 failed / 0 ignored**. This includes mixed multi-file commit, fault points before/between/after publish, restart recovery subprocess seams, unknown external revision protection, same-bytes external create collision, cooperative gate and path/checksum guards.
- Disposable MariaDB run using an owned schema under `FORGERUST_MCP_TEST_DATABASE_URL` (schema created and dropped by the harness): `cargo test --test code_grep --test mcp_stdio --test edit_workspace --no-fail-fast -- --nocapture --test-threads=1` reached `code_grep` **11 passed / 0 failed / 0 ignored** and `mcp_stdio` **6 passed / 0 failed / 0 ignored**. The new `edit_workspace` suite initially exposed a fixture metadata error, which was corrected to write the production `name/slug/root_path` contract. A fresh owned-schema rerun then passed **4 passed / 0 failed / 0 ignored**, including the real stdio edit lifecycle.
- A full disposable `cargo test --all-targets --no-fail-fast -- --test-threads=1` was started with an owned schema, but the run was stopped after concurrent rebuild contention and did not produce a valid exit-0 result. It is **NOT VERIFIED**, not counted as PASS.

Remaining gaps and limits:

- The real stdio edit lifecycle is now verified on the owned disposable schema; no fixture defect remains in this targeted suite.
- Full all-target disposable regression, clippy policy review, and remote CI evidence remain outstanding after the final source changes.
- Journal cleanup/receipt retention is bounded, but durable queue acknowledgement is currently a single receipt-level acknowledgement; per-path crash-window evidence still requires full MariaDB acceptance.
- The cooperative disk gate protects ForgeRust FileService readers/writers; non-cooperating external writers remain guarded by checksum/inode checks and fail-closed recovery, not by an OS-wide atomic multi-file lock.

Phase 4 remains **PARTIAL**. The previous fail-closed multi-file guard is now replaced by a durable journal boundary with production fault/restart evidence; acceptance is still open because the full disposable all-target regression and post-change remote CI evidence are unresolved.


## Revision 9 — Per-path receipt acknowledgement, queue identity and acceptance evidence

Status: **PARTIAL — per-path durable acknowledgement and MariaDB queue idempotency are implemented and targeted evidence passes; full all-target and clippy acceptance were started but blocked by concurrent Cargo rebuild contention and are not claimed.**

Before this revision, the report was PARTIAL through Revision 8. Revision 8 had durable journal/recovery, multi-file commit, generation CAS, strict patching, receipt queue dispatch and targeted `code_grep`/`mcp_stdio`/`edit_workspace` evidence. Remaining gaps were transaction-level receipt acknowledgement, queue crash-window and concurrency proof, worker/publication evidence, retention proof, clippy, and a completed disposable all-target run.

Implemented:

- Extended `CommittedPath` with durable `acknowledged` state separate from `queued`. A path is acknowledged only after its queue obligation is terminal and the current indexed checksum matches the current FileService bytes under a ready publication state. Unpublished or failed paths remain recoverable.
- Added `FileService::acknowledge_workspace_job` and `acknowledge_workspace_publication`; retention now removes only terminal acknowledged journals and never pending/recovery receipts. Restart recovery preserves per-path obligations and safely prunes bounded terminal journals and empty private orphan directories.
- Replaced receipt request keys based only on transaction position with a bounded SHA-256 identity derived from transaction, normalized path, event and published checksum. Existing Revision-8 legacy keys remain readable during recovery. Project scope remains part of the database uniqueness key.
- Added a MariaDB integration test for concurrent same-receipt insertion and project isolation, plus a partial-batch queue-failure test that keeps already-delivered and failed paths independently recoverable.
- Added retention/orphan cleanup coverage and publication checksum checks before per-path acknowledgement. Existing worker path continues to resume receipts before claiming jobs and does not replay filesystem writes.

Validation evidence:

- `cargo fmt --all --check`: PASS.
- `cargo check --all-targets`: PASS after the Revision-9 source changes (exit 0; existing warnings remain).
- `git diff --check`: PASS.
- `cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1`: source run was started after the final receipt changes; the process was interrupted by a competing Cargo build before a final exit code, so no new PASS is claimed from that interrupted run. Previous Revision-8 unit evidence remains historical only.
- Owned disposable MariaDB targeted run before the final per-path retention additions passed `edit_workspace` **4/4**, `code_grep` **11/11**, `mcp_stdio` **6/6**. A fresh concurrent queue test also passed **1/1** with two concurrent inserts returning one job per project. Because the retention/partial-batch changes were made after that run, they are not represented as final post-change acceptance evidence.
- `cargo clippy --lib --tests -- -D warnings` was started; repository policy warnings (existing unused dependency/unused variables) remain and no clean exit-0 result is claimed.
- Full owned-schema `cargo test --all-targets --no-fail-fast -- --test-threads=1` was started, but concurrent Cargo rebuild contention prevented a valid completion and the process was stopped. It is **NOT VERIFIED**, not PASS. The owned disposable schema was cleaned up by the harness.

Remaining gaps:

- Run the targeted MariaDB suite again after the final per-path/retention changes, including the new partial-batch and retention tests, without another Cargo build in parallel.
- Complete one serial owned-schema all-target run after build artifacts are ready; record exit code and pass/fail/ignored counts. Remote CI evidence remains unavailable in this workspace.
- Full publication/delete/stale-worker evidence remains limited to the existing production worker tests; no new final all-target publication run is claimed here.
- Cooperative disk gates still do not provide OS-wide atomic visibility for non-cooperating external readers/writers; checksum/inode conflicts remain fail-closed.

Phase 4 remains **PARTIAL**. Revision 9 closes the receipt data-model and queue idempotency gaps in code and adds production-shaped MariaDB tests, but acceptance cannot be marked complete without final post-change targeted evidence, clippy policy resolution, and a serial full disposable all-target exit `0`.

## Revision 10 — Final post-change validation, publication audit và full regression result

Status: **PARTIAL — all Phase 4 targeted production suites pass after the final changes, but the full disposable all-target regression has four failing targets and strict clippy has unresolved repository-wide diagnostics.**

Before this revision, the report was PARTIAL through Revision 9. Revision 9 had added per-path receipt acknowledgement, queue request identity, retention/orphan tests and MariaDB concurrency coverage, but its final targeted rerun, full all-target exit code and clippy policy result were still incomplete.

Implemented/fixed in this revision:

- Added bounded retry for cooperative FileService write-gate contention instead of turning a short worker/read overlap into a permanent `WorkspaceBusy` failure.
- Updated search integration fixtures to create project roots through FileService before exercising the guarded search/publication path, and to remove those roots through FileService during cleanup.
- Kept the workspace binding guard strict; corrected code-grep test fixtures to use the same trusted workspace ID as the request rather than weakening production validation.
- Updated watcher terminal polling to treat an idempotent same-checksum `skipped` job as terminal without hiding failed jobs.
- Revalidated receipt coordinator, MCP commit, worker claim and production integration symbols with `code_search -> code_read`. `enqueue_receipt` was not present in the current indexed symbol catalog after the source edit, so its verification used narrow source inspection and is recorded as MCP-index fallback rather than fresh `code_read` evidence.

Final targeted validation after the last source changes:

- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `git diff --check`: **PASS**.
- `cargo test --lib workspace_transaction --no-fail-fast -- --nocapture --test-threads=1`: **9 passed / 0 failed / 0 ignored**.
- Owned disposable MariaDB serial command `cargo test --test code_grep --test mcp_stdio --test edit_workspace --test worker_watcher --test search_code --no-fail-fast -- --test-threads=1`: **exit 0**; `code_grep` **11 passed**, `edit_workspace` **6 passed**, `mcp_stdio` **6 passed**, `search_code` **16 passed**, `worker_watcher` **9 passed**; **0 failed / 0 ignored**. Schema `forgerust_mcp_test_a2f4f73d376e49b68ebe7ee2d69d6d1c` was created and dropped by the harness.
- `cargo clippy --lib --tests`: **exit 0** with existing warnings. Repository workflow `.github/workflows/phase3-search.yml` requires format/check/full tests and does not require strict `-D warnings`.
- `cargo clippy --lib --tests -- -D warnings`: **exit 101**, 57 repository-wide diagnostics. Phase-specific diagnostics include the pre-existing/now-touched `FileService` conditional lint, `EditWorkspace` argument-count lint and patch parser complex-type lint; this is not an acceptance PASS.

Full disposable all-target regression:

- Command: `cargo test --all-targets --no-fail-fast -- --test-threads=1`, owned schema `forgerust_mcp_test_a9fe85cf674846a4957278f084ac9cfc`, serial harness, final worktree source.
- Result: **exit 101**. Four targets failed: `mcp_cli_tools_local_mutation` (`fresh_registry_code_search_is_default_project_tool` still expects the pre-Revision-8 six-tool catalog), `projects_api` (two lifecycle tests received 401), `search_api` (two HTTP tests returned 500), and `search_benchmark` (no successful samples). Other targets continued under `--no-fail-fast`; this is not a full PASS. Harness cleanup dropped the owned schema.
- The full run did execute the worker, graph, MCP disaster-recovery and many API targets; their individual PASS output is retained in `.forgerust/tmp/r8-r10-full.log`, but aggregate acceptance remains failed until the four targets are repaired and rerun.

Remote CI:

- Existing GitHub Actions run for baseline SHA `685074067429ba1f8bb74828038464f07355f175`: [run 48279725652](https://github.com/tienlavan77/rustforge/actions/runs/48279725652), conclusion **failure** in the Phase 3 search release gate. No CI run exists for this uncommitted Revision-10 worktree. Remote CI therefore does not provide acceptance evidence for this revision.

Remaining gaps:

- Update the fresh MCP registry acceptance expectation to include the nine project-bound edit tools, or explicitly separate global catalog from project projection according to the intended contract, then rerun the failing mutation target.
- Investigate the two project lifecycle 401 failures and two search HTTP 500 failures on the final source; they are full-regression defects, not hidden by targeted Phase 4 tests.
- Repair the benchmark fixture/publication precondition so it records successful samples, then rerun the benchmark target.
- Resolve or policy-exempt the three Phase-4 clippy diagnostics and rerun strict clippy if the repository policy is tightened. Remote CI for the final commit is still unavailable because the worktree is uncommitted.

Phase 4 remains **PARTIAL**. The targeted Phase 4 and worker/publication suites now pass on an owned disposable schema, but Definition of Done is not met while full all-target exit 0 and the four failing targets remain unresolved.

## Revision 11 — Four regression targets repaired and serial validation rerun

Status: **PARTIAL — the four Revision 10 regression targets now pass, and the complete local all-target command passed; owned-disposable-schema evidence and remote CI acceptance are still not established for this revision.**

Before this revision, the report was PARTIAL through Revision 10. The known failures were a stale MCP catalog assertion, missing FileService project roots in two search fixtures, server child JWT configuration precedence causing lifecycle 401 responses, and a benchmark fixture whose relative root could not pass the workspace read guard.

Implemented:

- Updated `fresh_registry_code_search_is_default_project_tool` to assert the current 15-tool builtin catalog and current registry counts, while retaining global denial, project binding, HTTP hiding, and override rejection assertions.
- Created and removed search API fixture roots through `FileService`; both projects in the cross-project isolation test now satisfy the real workspace guard without weakening production search behavior.
- Changed the benchmark fixture to use an absolute project-owned `.forgerust/tmp` root and create/remove it through `FileService`, producing successful latency samples and a real imports relation row.
- Passed `FORGERUST_AUTH_JWT_SECRET`, `FORGERUST_AUTH_JWT_ISSUER`, and `FORGERUST_AUTH_JWT_AUDIENCE` to spawned server processes so trusted prefixed configuration matches the token signer used by lifecycle tests.

Validation evidence after the Revision 11 changes:

- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `git diff --check`: **PASS**.
- `cargo clippy --lib --tests`: **exit 0**, with repository warnings only.
- Regression targets: `mcp_cli_tools_local_mutation` **13 passed**, `projects_api` **5 passed**, `search_api` **5 passed**, and `search_benchmark` **1 passed**; **0 failed** in the serial targeted run.
- Search benchmark now records successful samples for exact, Vietnamese, path, language, empty, and related cases; the related case reports a production-path imports row.
- Full local `cargo test --all-targets --no-fail-fast -- --test-threads=1`: **exit 0** in the available configured environment. The run reported one explicitly ignored test (`graph_reconciliation::migration_up_down_and_atomic_retry`), which is not counted as a pass.
- Post-edit `code_search` confirmed refreshed symbols for the changed test fixtures (`fresh_registry_code_search_is_default_project_tool`, `project_search_http_contract_is_authenticated_and_bounded`, `search_baseline_matrix`, and `start_server`).

Remaining limits:

- The full all-target run above was not executed with a newly created and explicitly recorded owned disposable schema in this turn; therefore it is local evidence, not disposable-schema acceptance evidence required by the plan.
- Strict `cargo clippy --lib --tests -- -D warnings` remains repository-wide noisy and is not a clean acceptance result; ordinary clippy exits 0.
- No remote CI run exists for this uncommitted worktree. The historical baseline CI failure remains historical evidence only.

Phase 4 remains **PARTIAL** pending a fresh serial owned-disposable-schema all-target run, explicit ignored-test accounting under that schema, and remote CI evidence after commit/push.

## Revision 12 — Owned-disposable acceptance attempt and final evidence boundary

Status: **PARTIAL — Revision 11 source and local regression fixes remain valid; the required fresh owned-disposable MariaDB run was attempted but blocked before schema creation because the configured database account was denied. No disposable PASS is claimed.**

Before this revision, the report was PARTIAL through Revision 11. Revision 11 had a local full all-target exit 0 and all four formerly failing targets passing, but it explicitly lacked a fresh owned disposable schema run.

Revision 12 review confirmed that the production boundaries remain intact:

- MCP catalog assertions still cover the 15-tool contract, global denial, project binding, HTTP hiding and bootstrap replay idempotency.
- Search fixtures still create and remove roots through `FileService`; `workspace_read_guard` and project isolation remain enforced.
- Benchmark relation rows are generated through parser/index/reconciliation production paths, not direct relation insertion.
- Lifecycle tests still use JWT signature, issuer, audience, expiry and role validation; child server configuration is supplied through trusted prefixed variables.
- Journal, checksum, publication, queue and acknowledgement guards were not weakened.

Post-edit evidence:

- `code_search` → `code_read` refreshed the changed search fixture checksum and source (`tests/search_api.rs`, current SHA-256 `98f6209b...`); the read was symbol-scoped and non-stale.
- Earlier Revision 11 local validation remains: format/check/diff-check PASS, ordinary clippy exit 0, regression targets `13 + 5 + 5 + 1` passed, and local full all-target exit 0 with one explicitly ignored test.
- No new source change was required by Revision 12; this revision is an acceptance/evidence closure attempt.

Owned-disposable run:

- Attempted fresh schema `forgerust_r12_<timestamp>_<random>` using the configured MariaDB account, before running migrations or tests.
- Schema creation failed with MariaDB `ERROR 1045 (28000): Access denied for user 'forgerust'@'localhost'`. Because the schema was never created, no migration, test, fixture, process, journal, receipt, or schema-drop PASS is claimed.
- The failure is an environment prerequisite, not evidence that the code or tests pass under a fresh disposable schema. The attempted schema name was not retained and no existing database was modified.

Clippy and remote status:

- `cargo clippy --lib --tests` remains the ordinary policy result from Revision 11: exit 0 with repository warnings.
- Strict `cargo clippy --lib --tests -- -D warnings` remains a repository-wide diagnostic failure and is not represented as PASS.
- No remote CI run exists for this uncommitted worktree.

Remaining gaps:

- Provide a MariaDB test account with `CREATE DATABASE` and required migration/test privileges, then rerun the exact Revision 12 serial owned-disposable command and record schema creation, migration, pass/fail/ignored counts, cleanup and drop.
- Keep Phase 4 **PARTIAL** until that fresh disposable evidence exists; the local full exit 0 cannot substitute for it.

## Revision 12 — Fresh owned-disposable acceptance completed

Status: **LOCAL ACCEPTED — chờ Remote CI**. Fresh disposable MariaDB acceptance passed after correcting the URL encoding for the configured password (`@` encoded as `%40`).

The previous attempt failed because the password was parsed incorrectly from the connection URL, then a second attempt exposed missing grants on the newly created schema. After confirming both `forgerust@localhost` and `forgerust@127.0.0.1` have `ALL PRIVILEGES ON *.*`, the complete run succeeded.

Owned-disposable evidence:

- Created fresh schema `forgerust_r12_1796952166_1356` with the test account.
- Used production migrations and the encoded URL `mysql://forgerust:***%40***@127.0.0.1:3306/<schema>`; the password is intentionally redacted here.
- Ran `cargo test --all-targets --no-fail-fast -- --test-threads=1`: **exit 0**.
- Full run included all targets; no failed tests were reported.
- Explicit ignored test: `graph_reconciliation::migration_up_down_and_atomic_retry` (requires `R6_ISOLATED_DATABASE_URL`); ignored is not counted as PASS.
- Phase 4 regression targets passed: `mcp_cli_tools_local_mutation` **13**, `projects_api` **5**, `search_api` **5**, `search_benchmark` **1**.
- Phase 4 targeted suites passed: `workspace_transaction` **9**, `code_grep` **11**, `mcp_stdio` **6**, `edit_workspace` **6**, `worker_watcher` **9**, `search_code` **16**.
- `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check`, and ordinary `cargo clippy --lib --tests` all passed; ordinary clippy exited 0 with existing warnings.
- Schema cleanup completed successfully with `schema_drop_exit=0`; test roots and process fixtures completed their normal teardown paths.

Strict and remote limits:

- Strict `cargo clippy --lib --tests -- -D warnings` remains a repository-wide diagnostic failure and is not required by the current ordinary-clippy workflow; no broad suppressions were added.
- No remote CI run exists for this uncommitted worktree. Remote acceptance is therefore pending commit/push and the resulting exact CI run.

Phase 4 is **LOCAL ACCEPTED — chờ Remote CI**. The fresh owned-disposable gate is now satisfied; it must not be labeled fully completed until the required remote CI evidence exists.

## Revision 13 — Remote CI coverage audit

Status: **LOCAL ACCEPTED — chờ Remote CI**. No production source change was required for this revision; it verifies the remote workflow contract and records its coverage limits.

Report history was read before this append. Revision 12 established fresh owned-disposable MariaDB acceptance with full local all-target exit 0, while strict clippy remained diagnostic-only and no run existed for the current uncommitted source. Revision 13 therefore audits whether the repository workflow can provide the required remote evidence.

Workflow audit:

- Workflow: `.github/workflows/phase3-search.yml` (`ForgeRust Phase 3 Search Validation`).
- Triggers: `push`/`pull_request` paths for `src`, `tests`, `migrations`, validation script, Cargo files and the workflow itself; manual `workflow_dispatch` is also available.
- Runner provisions MariaDB 11.8 and runs `scripts/validate-search-phase3.sh`.
- The script runs `cargo fmt --check`, `cargo check --all-targets`, and `cargo test --all-targets --no-fail-fast`.
- The workflow does not explicitly run `cargo clippy --lib --tests`, does not force serial `--test-threads=1`, and does not create an owned disposable schema distinct from its service database.
- The all-target command provides broad target coverage, but the workflow currently has no explicit Phase 4 evidence report for journal/receipt cleanup, per-target counts, ignored-test reasons, or remote schema/process cleanup.
- The workflow is named Phase 3 and has no completed run for the current uncommitted source. The historical baseline run remains unrelated to Revision 12/13 acceptance.

Repository hygiene checks:

- `git diff --check`: **PASS**.
- A scoped diff scan found no database URL, JWT secret, password, token, or staged-content literal introduced by this revision.
- No workflow was weakened, no test was un-ignored, and no production guard was changed to manufacture remote coverage.

Remote status:

- Exact commit SHA for the validated Revision 12 source is not present on a pushed branch; therefore there is no eligible GitHub Actions run ID, URL, conclusion, or remote test count to record.
- Required Phase 4 remote coverage is **NOT PRESENT / NOT VERIFIED** until a commit containing the validated source is pushed and a workflow covering the required targets completes.

Acceptance decision:

- Keep **LOCAL ACCEPTED — chờ Remote CI**.
- Do not mark `COMPLETED / ACCEPTED` from the local disposable run or the historical Phase 3 workflow result.
- If a future remote run only executes the current Phase 3 script, report Phase 4 targets as `PASS — local owned-disposable only` unless the run logs prove their execution and cleanup evidence.

## Revision 14 — Phase 4 remote workflow and serial gate implemented

Status: **LOCAL ACCEPTED — chờ Remote CI**. Revision 14 required implementation of the remote execution plan; an audit-only report was insufficient.

Implemented according to the plan:

- Added `.github/workflows/phase4-edit-workspace.yml` as a separate Phase 4 workflow, preserving the existing Phase 3 workflow.
- Added executable `scripts/validate-code-grep-phase4.sh` with the required serial gates:
  - `cargo fmt --all --check`
  - `cargo check --all-targets`
  - `git diff --check`
  - `cargo clippy --lib --tests`
  - `cargo test --lib workspace_transaction --no-fail-fast -- --test-threads=1`
  - the four regression targets (`mcp_cli_tools_local_mutation`, `projects_api`, `search_api`, `search_benchmark`)
  - Phase 4 targets (`code_grep`, `mcp_stdio`, `edit_workspace`, `worker_watcher`, `search_code`)
  - full serial `cargo test --all-targets --no-fail-fast -- --test-threads=1`
- Workflow triggers cover source, test, migration, Cargo, validation-script and workflow changes, plus manual dispatch.
- Workflow provisions MariaDB 11.8, waits for readiness, uses a dedicated Phase 4 service database, and runs the gate script serially without competing Cargo processes.
- Failure diagnostics are redacted before artifact upload; credentials, JWT values and database URLs are not copied into reports.
- Workflow permissions are restricted to `contents: read`; the existing Phase 3 workflow was not weakened or removed.

Local validation of the new gate:

- `bash -n scripts/validate-code-grep-phase4.sh`: **PASS**.
- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- `git diff --check`: **PASS**.
- `./scripts/validate-code-grep-phase4.sh`: **PASS** for format, check, diff, ordinary clippy, workspace transaction, regression targets, Phase 4 targets and full all-targets.
- Script evidence: workspace transaction **9 passed**, regression targets **24 passed**, Phase 4 targets **48 passed**, full all-target run **exit 0**; one explicitly ignored graph reconciliation test remains excluded from pass counts.

Remote status and limits:

- No commit or push was performed in this revision, so there is no exact remote SHA, workflow run ID, URL or conclusion yet.
- The workflow uses a dedicated service database per CI job, which is isolated for that run; it does not create a second disposable schema inside the job. This limitation is recorded rather than overstated.
- Process, fixture-root, journal and receipt cleanup are exercised by the serial test suites, while the workflow artifact contains only redacted diagnostics on failure.
- Phase 4 remains **LOCAL ACCEPTED — chờ Remote CI** until this workflow runs successfully for the exact pushed SHA and its required coverage is reviewed.

## Revision 15 — Remote Phase 4 workflow passed on exact SHA

Status: **COMPLETED / ACCEPTED** for the Phase 4 local-plus-remote gate.

Remote evidence:

- Commit SHA: `05217372331070819250c64b727f190a0bb1eb71`.
- Workflow: `ForgeRust Phase 4 Edit Workspace and Publication Gate`.
- Run ID: `48700408441`.
- Run URL: https://github.com/tienlavan77/rustforge/actions/runs/48700408441
- Conclusion: **success**.
- Required Phase 4 job: **success**.
- MariaDB 11.8 readiness and MariaDB client utilities, including `mariadb-dump`: **PASS**.

Remote coverage:

- Format, all-target check, diff check and ordinary clippy passed.
- `workspace_transaction`: **9 passed**.
- Regression targets (`mcp_cli_tools_local_mutation`, `projects_api`, `search_api`, `search_benchmark`): **24 passed**.
- Phase 4 targets (`code_grep`, `mcp_stdio`, `edit_workspace`, `worker_watcher`, `search_code`): **48 passed**.
- Full serial all-target command: **success**, with no failed tests. The explicitly ignored `graph_reconciliation::migration_up_down_and_atomic_retry` remains listed separately and is not counted as a pass.
- The workflow propagated `FORGERUST_DATABASE_URL` to subprocess tests and installed the dump utility required by `mcp_disaster_recovery`.

Cleanup and evidence handling:

- MariaDB service and test job cleanup completed under GitHub Actions teardown.
- Failure diagnostics are configured to be redacted before artifact publication; this successful run required no failure artifact.
- No credentials, JWT values, staged bytes or raw sensitive responses were copied into this report.

Remote limitations:

- The workflow uses an isolated MariaDB service database per job rather than creating a second disposable schema inside the job; this remains explicitly recorded.
- Strict clippy with `-D warnings` remains outside the repository's ordinary CI policy and is not claimed as a pass.

Phase 4 is **COMPLETED / ACCEPTED** for the implemented scope: fresh owned-disposable local acceptance and the required Phase 4 remote workflow pass on validated source. The ignored migration test and strict-clippy policy limitation remain explicit non-gates.
