# ForgeRust Skills Phase 3 — Revision 3 Report

## Implemented

- Added `skills::source_loader` with separate global and project source boundaries.
- Global loading requires `FORGERUST_GLOBAL_SKILLS_ROOT`, canonicalizes the configured directory and rejects absolute/traversal/non-`SKILL.md` paths.
- Project loading uses the selected project’s `FileService`; it requires a positive project ID and safe relative `SKILL.md` path.
- Updated the skill loader to read a catalog source file when a valid source locator exists, recompute the checksum from the bytes actually read and preserve the existing DB projection fallback for legacy/API fixtures whose source file is unavailable.
- Kept active status, expected checksum, expected revision, content bounds, project isolation and bounded reference loading guards.
- Added source boundary tests for unsafe global paths and missing global configuration.

## Source-of-truth policy

```text
Configured source file available: source file is authoritative and checksum-verified
Source file unavailable for legacy/API fixture: existing database projection fallback is retained
No arbitrary path or silent project-root fallback is allowed
```

The fallback is explicit compatibility behavior for catalog rows whose `source_path` is not a validated skill locator. A future ingest revision should persist canonical source locators and remove fallback for those sources after migration evidence exists.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_source: added boundary coverage
```

The complete Phase 2 regression suite remains the remote-verified baseline from workflow `47138131379`; no Phase 3 remote workflow was run. Existing warnings remain.

## Acceptance

```text
Runtime-neutral source loading: PASS local
Project source boundary: PASS local contract
Global source loading: PARTIAL — configured root is required and not present in the default environment
Agent runtime integration: DEFERRED — no runtime agent framework
Per-project membership authorization: DEFERRED — Admin-only policy
Phase 3 / Revision 3: PARTIAL
Remote CI: NOT RUN
```
