# ForgeRust Skills Phase 1 — Revision 3 Report

## Implemented

- Added shared `skills::ingest::ingest` for Folder, CLI-style and API-style requests.
- Added bounded `SkillMetadata`, `SkillIngestRequest`, source evidence, typed outcomes (`Added`, `Updated`, `Unchanged`) and `SkillIngestResult`.
- Enforced global/project scope validation, including project existence and project isolation.
- Computed skill and reference checksums from server-owned content; caller-provided reference checksums are ignored.
- Added transactional insert/update and atomic reference replacement. Existing skill IDs remain stable on updates.
- Added deterministic unchanged detection including metadata, content checksum and reference checksums.
- Rejected duplicate/escaping references, invalid metadata, unsupported precedence, oversized content and missing projects before mutation.
- Added integration tests covering added/updated/unchanged behavior, reference replacement, global/project isolation and invalid input rejection.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1: PASS (2 passed)
cargo test --test skill_parser --no-fail-fast -- --test-threads=1: PASS (3 passed)
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1: PASS (1 passed)
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1: PASS (1 passed)
```

The ingest integration tests ran against the configured MariaDB environment. Existing repository/compiler warnings remain. Full all-target execution was not repeated after the final ingest-only edits; remote CI: `NOT RUN`.

## Boundary status

R3 shared ingest is implemented and production adapters are intentionally not added yet. Folder, CLI and API adapters must call this shared ingest boundary in the next phase; they must not add their own SQL or persistence logic.

```text
Skill catalog Phase 1 / Revision 3: PASS local ingest and scope tests
Remote CI: NOT RUN
```
