# ForgeRust agent skills

Skills installed for ForgeRust code work:

```text
forgerust-coder/          ForgeRust boundaries, workflow, and integrity invariants
rust-best-practices/      Idiomatic Rust writing and refactoring guidance
rust-review/              Prioritized Rust and ForgeRust code-review workflow
```

For post-release search/index/graph/worker changes, `forgerust-coder/references/search-code-continuation.md` defines workstream gates, evidence boundaries, and validation selection.

## Precedence

Apply `forgerust-coder` and its references to every ForgeRust code change. For Rust design and review, also apply `rust-best-practices` or `rust-review` as appropriate.

When generic Rust guidance conflicts with ForgeRust project scope, FileService, evidence-backed relation resolution, transaction, publication, or release-evidence rules, the ForgeRust rules take precedence.

MCP, Bevy-specific guidance, and `rust-port` are not installed as part of this ForgeRust skill set.
