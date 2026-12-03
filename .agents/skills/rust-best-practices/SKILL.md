---
name: rust-best-practices
description: Write and improve idiomatic, robust, maintainable Rust for ForgeRust. Use for Rust modules, functions, types, errors, async code, tests, Cargo configuration, and rustdoc. ForgeRust integrity and project-boundary rules override generic Rust guidance.
---

# Rust best practices for ForgeRust

Use this skill when writing, refactoring, debugging, or explaining Rust. This is an adapted application-focused guide based on BeautifulRust. It excludes Bevy, MCP, and migration-specific guidance.

## Priority and project context

Apply rules in this order:

1. ForgeRust project, authorization, filesystem, evidence, transaction, publication, and release invariants.
2. Rust compiler and soundness requirements.
3. Application/API design and maintainability guidance below.

Before changing integrity-sensitive code, read:

- `../forgerust-coder/references/forgerust-invariants.md`
- `../forgerust-coder/references/review-rubric.md`

ForgeRust rules override generic advice when they conflict. In particular, never infer graph relationships from names or paths, never bypass `FileService`, bind `project_id` at every data boundary, and do not complete a worker job before the indexing transaction commits.

## Before handing back code

Inspect the target file and its production path first. Then run checks appropriate to the changed boundary:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

For search/index/worker changes also run the targeted suites and project validation defined by `forgerust-coder/SKILL.md`. Report passed, failed, and ignored tests separately. Local results are not remote CI evidence.

Do not blindly require `cargo clippy --all-features -- -D warnings` for every ForgeRust change. Run clippy when appropriate, review existing lint policy, and do not hide integrity defects behind lint configuration.

## Rust-shaped code

- Model fallible operations with `Result`, absence with `Option`, ownership with types, and alternatives with enums.
- Prefer types that make invalid states difficult to construct: validated newtypes, data-carrying enums, and explicit states instead of ambiguous flags.
- Keep application code concrete and direct; do not introduce speculative traits or generic layers.
- Keep ownership intentional. Borrow when only reading, take ownership when storing or consuming, and avoid clones used only to satisfy the borrow checker.
- Prefer `&str`, `&[T]`, `&T`, `&Path`, and `Duration` at appropriate API boundaries rather than `&String`, `&Vec<T>`, or stringly typed paths.
- Use `PathBuf` and owned strings in stored structs when ownership is required.
- Keep public fields private unless passive data and compatibility require otherwise.

## Types and API design

- Use enums or named option types where a boolean argument would hide meaning.
- Use newtypes for semantically distinct identifiers when they prevent accidental mixing; preserve existing ForgeRust IDs and database contracts unless a migration is explicitly required.
- Use `Option` for absence, never sentinel values such as empty strings or `-1`.
- Derive `Debug` and applicable standard traits for public types; ensure equality, ordering, and hashing use consistent fields.
- Implement `Display` and `std::error::Error` for public library errors. ForgeRust application errors should preserve path, project, job stage, and source context without exposing secrets.
- Keep visibility private by default and avoid leaking dependency types through public application APIs.
- Do not introduce a generic abstraction merely to satisfy a style rule; preserve the smallest production-path change.

## Errors, panics, and resources

- Bad input, I/O failures, database failures, parser failures, and worker failures must return errors or transition to the correct failed/retry state.
- Never use `unwrap()` or `expect()` on externally reachable input or fallible production operations. An intentional invariant panic must include a reason and be documented.
- Do not erase useful causes with `map_err(|_| ...)`; preserve source context and identify project/path/job stage without secrets.
- Do not hold a `MutexGuard` or database transaction guard across `.await` unless the surrounding API explicitly guarantees the behavior and the lock scope is safe.
- Complete jobs only after the production transaction commits. Retry lock contention after releasing the transaction.
- Destructors should not panic, block, or be the only place where a required persistence operation occurs.

## Async and concurrency

- Use bounded concurrency and explicit leases, heartbeats, timeouts, and retry limits where the worker contract requires them.
- Keep lock scopes short; do not call user-controlled code while holding a lock.
- Move CPU-heavy parsing or indexing off the async executor when it can block progress.
- Make cancellation and shutdown behavior explicit for workers.
- Preserve deterministic ordering in search output, graph publication, and tests; never rely on `HashMap` iteration order.

## Modules, dependencies, and logging

- Keep modules focused on a responsibility and use the repository's existing module layout.
- Do not add a dependency when the standard library or existing crate is sufficient.
- Avoid glob imports except where an established framework prelude is required.
- Use structured `tracing`/`log` events instead of `println!` or `dbg!` in services and workers. Never log credentials or secrets.
- Keep migrations, parser evidence, index facts, relation resolution, publication, and search guards explicit rather than hiding them behind generic helpers.

## Documentation

Follow ForgeRust's bilingual documentation rules for every new or modified code file:

- Add a concise bilingual module/file summary before imports where the format allows comments.
- Add an adjacent bilingual documentation comment for every named function, method, handler, helper, async function, and test touched or introduced.
- Document security, root-confinement, project-scope, checksum, transaction, rollback, and publication invariants where relevant.
- Public Rust APIs should document `# Errors`, `# Panics`, and `# Safety` when applicable.
- Comments explain behavior, invariant, or why; do not add misleading or syntax-only comments.

## Tests

- Test observable behavior and state transitions, not only constants or implementation details.
- For index/graph changes, exercise the production parser/index/worker path. Do not insert live relations directly with SQL in acceptance tests.
- Cover project isolation, idempotency, current/stale/deleted evidence, publication guards, and failure propagation when those boundaries are changed.
- Keep ignored tests explicit and current; ignored is not PASS.
- Use contextual assertions and deterministic fixtures. Separate parser-boundary evidence, in-process worker evidence, subprocess evidence, and remote CI evidence.
- Fuzz untrusted parsers and benchmark only when the repository requirement justifies the setup.

## Unsafe and FFI

- Prefer safe standard-library or audited crate APIs.
- Keep unsafe blocks small and add a `// SAFETY:` comment describing the upheld invariant.
- Every `unsafe fn` needs `# Safety` documentation. Do not use `transmute` to evade type or lifetime checks or `unsafe impl Send/Sync` to silence the compiler.
- Keep unsafe outside ForgeRust indexing/search boundaries unless a concrete requirement and review exist.

## Final checklist

- ForgeRust invariants were read and preserved.
- `project_id` is bound at every database boundary.
- File access uses `FileService` and remains root-confined.
- Parser candidates remain evidence until authoritative resolution.
- Current/stale/ambiguous/deleted/publication guards remain intact.
- Worker completion happens after commit and failures are not swallowed.
- Search and tests are deterministic and bounded.
- Bilingual summaries and function docs are present for touched code.
- `cargo fmt --check` and appropriate checks were run.
- Ignored tests, local validation, and remote CI evidence are reported separately.
