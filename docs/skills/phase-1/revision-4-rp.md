# ForgeRust Skills Phase 1 — Revision 4 Report

## Implemented

- Added `forgerust skills scan` and `forgerust skills add` command definitions with explicit scope flags, dry-run and JSON output options.
- Added CLI adapters that call the shared scanner and `skills::ingest::ingest` boundary instead of adding persistence logic.
- Added authenticated Admin-only HTTP routes: `POST /api/skills` and `PUT /api/skills/{scope}/{slug}`.
- Added HTTP DTOs and safe response mapping for outcome, ID, scope, slug, version, checksum and reference count.
- Enforced explicit global/project scope and rejected URL/body scope or slug conflicts.
- Added CLI parser tests for project scope and mutually exclusive scope flags.
- Added API adapter contract coverage and retained R1/R2/R3 regression tests.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test skills_cli --no-fail-fast -- --test-threads=1: PASS (2 passed)
cargo test --test skills_api --no-fail-fast -- --test-threads=1: PASS (1 passed)
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1: PASS (2 passed)
cargo test --test skill_parser --no-fail-fast -- --test-threads=1: PASS (3 passed)
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1: PASS (1 passed)
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1: PASS (1 passed)
```

The targeted adapter and regression tests passed against the configured MariaDB environment. Full all-target execution after the final R4 adapter changes was not repeated. Existing warnings remain; remote CI: `NOT RUN`.

## Boundary status

R4 adapter code is present. Full HTTP authorization/integration evidence and a production-quality global folder scan adapter still need deeper integration coverage; therefore this revision is recorded as `PARTIAL` rather than claiming full R4 acceptance.

```text
Skill catalog Phase 1 / Revision 4: PARTIAL local adapter implementation
Remote CI: NOT RUN
```
