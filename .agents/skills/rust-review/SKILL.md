---
name: rust-review
description: Review ForgeRust Rust code, diffs, modules, workers, repositories, parsers, APIs, tests, and migrations for correctness, soundness, integrity, idiom, and maintainability. Use when asked to review, audit, critique, check, grade, or explain what is wrong with Rust code.
---

# Rust review for ForgeRust

Review code and produce a prioritized report. Do not rewrite code unless the user explicitly asks for fixes. Review exactly the requested file, module, crate, or diff and inspect only nearby code needed to verify consequences.

## Review scope

1. Identify whether the target is application code or a public library/API.
2. Read `Cargo.toml` for edition, Rust version/MSRV, features, and lint policy.
3. For changed code, inspect the changed lines and the production path they affect.
4. For ForgeRust index, graph, worker, API, or test changes, read:
   - `../forgerust-coder/references/forgerust-invariants.md`
   - `../forgerust-coder/references/review-rubric.md`
5. Do not infer a relation from a name, basename, symbol, or path similarity while reviewing evidence or tests.
6. For post-release search/index/graph/worker work, read `../forgerust-coder/references/search-code-continuation.md` and separate in-process, subprocess, local, and remote evidence.

## Tools first

When the toolchain and environment permit, run:

```bash
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -W clippy::pedantic
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

For search/index/worker changes, run the relevant targeted suites and `./scripts/validate-search-phase3.sh` when the environment supports them. Do not paste raw lint output; group repeated warnings and omit pedantic warnings that do not affect the reviewed code. Report unavailable tools, failures, ignored tests, local results, and remote CI evidence separately.

## Priority order

### Must fix — correctness and integrity

- Cross-project query, update, delete, or relation resolution.
- Filesystem/root-confinement bypass or direct filesystem access that bypasses `FileService`.
- Stale, ambiguous, unresolved, unsupported, or deleted evidence returned as current/resolved.
- Worker job completed before the indexing transaction commits.
- Index/relation errors swallowed or converted into successful completion.
- Retry or re-index creates duplicate logical relations.
- Publication, version, checksum, or endpoint-current guards bypassed.
- CLI/HTTP semantics diverge from the shared domain search path.
- Direct relation insertion in live acceptance tests.
- Secret or credential leakage in logs or diagnostics.
- Reachable panic, unsound unsafe code, broken trait contracts, lock guard held across `.await`, or integer/ cast behavior that can corrupt external input.

### Should fix — meaningful maintainability or behavior cost

- Missing checksum/index/publication evidence on a relation.
- Unbounded query, related-result, polling, retry, or concurrency behavior.
- Mutation path that fails to invalidate or revalidate dependent relations.
- Tests that assert a file row but not job, relation, publication, or search state.
- Ignored test without an explicit current reason.
- Error messages that lose project/path/job-stage context without exposing secrets.
- `&String`/`&Vec<T>` where a borrowed slice/string/path is appropriate, needless clones, or a public boolean mode parameter.
- Public error/API items that omit required traits or documentation.

### Consider — idiom and polish

- Nondeterministic `HashMap` ordering in output or tests.
- Duplicate repository/query logic that could use the shared domain path.
- Missing bilingual summary or adjacent documentation for touched functions.
- Unnecessary `#[allow]`, glob imports, string concatenation, or overly long iterator chains.
- Documentation examples that should be executable or explicitly illustrative.

## Report format

Use this structure:

```markdown
# Rust review: <scope>

<Assumption about application/library, overall verdict, most important issue, and tools run.>

## Must fix
### 1. <title> (`file:line`)
**Rule:** <rule and source>
**Failure scenario:** <concrete input/state and wrong result>
**ForgeRust impact:** <which invariant is violated>
**Fix:**
```rust
<smallest relevant change>
```

## Should fix
...

## Consider
...

## What's already good
- <specific strengths>
```

Every finding must include a location (`file:line` or `whole file`), severity, concrete failure scenario, violated rule/invariant, and minimal fix. Cite a discoverable rule such as a ForgeRust invariant, clippy lint, Rust API Guidelines code, Effective Rust item, or safety rule. Group repeated findings and keep the report proportionate.

Do not report style preferences as correctness defects. Respect documented intent. Do not claim a capability from a unit fixture when the production worker/API path was not exercised.

## ForgeRust acceptance checklist

Before closing a review, verify:

- all reads and writes remain project-scoped;
- FileService remains the filesystem boundary;
- parser candidates are not treated as resolved relations without authoritative evidence;
- stale, ambiguous, unresolved, unsupported, and deleted relations are filtered;
- indexing transaction, job completion, reconciliation, publication, and search visibility are distinguished;
- retries are bounded and idempotent;
- CLI and HTTP use shared domain semantics;
- ignored tests and out-of-scope evidence are reported honestly;
- bilingual documentation and targeted validation match the changed boundary.
