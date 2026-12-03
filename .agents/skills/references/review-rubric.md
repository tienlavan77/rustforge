# ForgeRust Review Rubric

Review changed code in this order. A correctness or integrity defect outranks style.

## Must fix

- Cross-project query, update, delete, or relation resolution.
- Filesystem/root-confinement bypass.
- Stale, ambiguous, unresolved, or deleted evidence returned as current/resolved.
- Worker job completed before transaction commit.
- Index/relation error swallowed or converted to successful completion.
- Retry or re-index creates duplicate logical relations.
- Publication/version/checksum guard bypass.
- CLI/HTTP semantic results diverge from shared domain search.
- Direct relation insertion in live acceptance tests.
- Secret or credential leakage in logs/diagnostics.

## Should fix

- Missing checksum or index/publication evidence on a relation.
- Unbounded query, related-result, polling, or retry behavior.
- Mutation path that does not invalidate or revalidate dependent relations.
- Test that asserts a file row but not job, relation, publication, or search state.
- Ignored test whose reason is not explicit and current.
- Error messages that do not identify project/path/job stage without exposing secrets.

## Consider

- Duplicate repository/query logic that can use the shared domain path.
- Missing bilingual summary or adjacent function documentation.
- Non-deterministic ordering or timing-sensitive tests.
- Clippy/rustfmt improvements that do not obscure the domain invariant.
- Documentation examples that should be executable or explicitly marked illustrative.

## Finding format

For every finding, include:

```text
file:line
severity
specific failure scenario
why it violates a ForgeRust invariant
minimal fix
```

Do not report style preferences as correctness findings. Do not claim a capability is fixed from a unit fixture when the production worker/API path was not exercised.
