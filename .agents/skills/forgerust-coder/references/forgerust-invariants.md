# ForgeRust Invariants

## Project and authorization scope

- Bind `project_id` at every database read and write boundary.
- Do not resolve a path, symbol, relation, or candidate across projects.
- Keep authorization checks at the HTTP/API boundary and preserve domain scope below it.

## Filesystem boundary

- Use `FileService` for project-relative reads, writes, deletes, and checksum validation.
- Keep paths confined to the project root.
- Do not use direct filesystem access in live acceptance tests to bypass FileService behavior.

## Evidence-backed indexing and graph

- A parser candidate is evidence, not a resolved relation.
- Resolve only from explicit, authoritative evidence present in the source/index contract.
- Never resolve from basename, symbol name, path similarity, or first candidate.
- Preserve `resolved`, `unresolved`, `ambiguous`, `stale`, and `unsupported` semantics.
- Do not expose stale, ambiguous, unresolved, or deleted edges as current/resolved.

## Worker and transaction lifecycle

Treat these as separate stages:

```text
watcher event
 -> durable job
 -> worker claim/lease
 -> file/index transaction
 -> reconciliation
 -> publication
 -> search/API result
```

- A watcher event is not proof of indexing.
- A file row is not proof of graph publication.
- Complete a job only after its production transaction commits.
- On index failure, fail or retry the job; do not report completed.
- Retry lock contention after releasing the transaction.
- Re-index and retry must not create duplicate logical relations.

## Current evidence

For a relation to be current, verify the applicable contract:

- both endpoint files exist in the same project;
- endpoint checksums match stored snapshots;
- index/publication versions are compatible;
- resolution status is current/resolved;
- deleted or stale endpoints are excluded.

## Search and adapters

- Keep CLI and HTTP on the shared domain search path.
- Do not add SQL specific to one adapter.
- Preserve deterministic ordering and bounded input/limits.
- Do not weaken current/publication guards to make a test pass.

## Release evidence

- Separate local validation from remote CI evidence.
- Report ignored tests explicitly; an ignored test is not a capability pass.
- State verified scope, partial scope, blocked scope, and out-of-scope work separately.
- Do not claim subprocess, rename, failure-injection, or MCP capability without direct evidence.
