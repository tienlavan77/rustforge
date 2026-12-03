# ForgeRust Skills Phase 1 — Revision 5 Report

## Implemented

- Added `scanner::scan_relative` so CLI scan roots remain project-relative and pass through `FileService` path confinement.
- Updated `forgerust skills scan` to require project context, reject invalid scope values, scan only relative project paths and ingest each valid skill through the shared ingest service.
- Preserved per-skill invalid results and deterministic scan summaries; dry-run skips ingest mutation.
- Retained explicit global/project scope checks for CLI add and HTTP create/update.
- Kept HTTP skill routes behind authentication and Admin RBAC, with URL/body scope and slug conflict validation.
- Added and ran targeted CLI/API/ingest/parser/scanner/metadata tests.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_cli: PASS (2 passed)
skills_api: PASS (1 passed)
skill_ingest: PASS (2 passed)
skill_parser: PASS (3 passed)
skill_scanner: PASS (1 passed)
skills_metadata: PASS (1 passed)
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full local all-target validation completed after the final R5 changes. One pre-existing graph migration test and one worker relation test remain ignored by their existing environment/coverage conditions. Existing compiler warnings remain. Remote CI: `NOT RUN`.

## Boundary status

The R5 changes close the relative-root and full-validation gaps. The global folder contract remains intentionally project-backed: the current FileService requires a registered project root, so a host-level global skill directory is not silently treated as a project path. A future global catalog adapter needs an explicit configured global root and authorization policy.

```text
Skill catalog Phase 1 / Revision 5: PASS local adapter and regression validation
Remote CI: NOT RUN
```
