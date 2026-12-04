# ForgeRust Skills Phase 4 — Revision 1 Report

## Implemented

- Added project scan auto-resolution when `--project-id` is omitted: the CLI reuses the registered-project resolver and requires an exact canonical root match.
- Added `--yes` to `skills scan` for non-interactive mutation.
- Added real global scan support through the configured `Settings.global_skills_root`; global scans do not use a project `FileService`.
- Added global scanner traversal with bounded skill/reference discovery and symlink skipping/confinement.
- Global ingest now uses `SkillScope::Global`; project ingest keeps the resolved project scope.
- Global roots are constrained to the configured approved root and global mutation requires confirmation unless `--yes` is supplied.
- Existing dry-run behavior remains non-mutating and JSON output remains prompt-free.

## CLI behavior

```text
project scan from registered root without --project-id: supported
explicit --project-id scan: supported
global scan requires FORGERUST_GLOBAL_SKILLS_ROOT: enforced
global --root outside configured root: rejected
global mutation without --yes in non-interactive mode: rejected
global --dry-run: no ingest mutation
global ingest scope: project_id = NULL
project ingest scope: project_id = resolved project ID
```

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_cli: PASS (3 passed)
skill_scanner: PASS (1 passed)
cargo test --all-targets --no-fail-fast -- --test-threads=1: PASS
```

Full local test execution passed. Existing documented ignored graph migration and worker relation tests remain ignored; existing compiler warnings remain. Remote exact-SHA CI: `NOT RUN`.

## Acceptance

```text
Project auto-resolution: PASS local
Explicit project scan regression: PASS local
Global configured-root scan: PASS local implementation
Global project_id = NULL semantics: implemented
Confirmation/dry-run/--yes: implemented
Scope/path/security boundary: PASS local contract
Phase 4 / Revision 1: PASS local
Remote exact-SHA: NOT RUN
```
