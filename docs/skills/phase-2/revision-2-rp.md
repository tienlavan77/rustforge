# ForgeRust Skills Phase 2 — Revision 2 Report

## Implemented

- Added `forgerust skills search` CLI command with explicit `--scope global` or `--project-id`, query, language, task, limit and JSON output.
- Added HTTP endpoint `GET /api/projects/{id}/skills/search` using the shared `SkillSearchRequest -> skill_search::search` path.
- Added an agent-facing `skills::agent::discover` adapter that accepts server-bound project context and does not access repository/SQL directly.
- Added lifecycle/checksum integration coverage for active, stale, deleted, invalid and checksum-mismatched catalog rows.
- Preserved project precedence, global-only visibility, bounded filters, deterministic ranking and bounded reference evidence.
- Added CLI parser coverage for the search contract.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_search: PASS (2 passed)
skills_cli: PASS (3 passed)
skills_api: PASS (1 passed)
skill_ingest: PASS (2 passed)
skill_parser: PASS (3 passed)
skill_scanner: PASS (1 passed)
skills_metadata: PASS (1 passed)
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full local all-target validation completed after the final changes. Existing warnings remain. Two existing tests remain ignored under their documented conditions: one isolated graph migration test and one worker relation coverage test. Remote CI: `NOT RUN`.

## Boundary status

The shared search domain, CLI adapter, HTTP route and agent-facing contract are implemented. HTTP routes remain protected by the existing authenticated Admin route policy; project-specific role policy and a full live HTTP skill fixture are not yet independently evidenced. Therefore this revision is recorded as `PARTIAL`, despite the full local test suite passing.

```text
Skill search Phase 2 / Revision 2: PARTIAL local implementation and validation
Remote CI: NOT RUN
```
