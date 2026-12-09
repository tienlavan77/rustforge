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

## Code search and code read requirement

Agents must use the project-bound MCP `code_search` tool as the primary code-navigation tool **throughout the task**, not only once at startup. Call it again when locating new symbols/files, tracing callers/callees or relations, switching boundaries, checking tests, and verifying changes.

Kết quả `code_search` chỉ là candidate/evidence. After each relevant result, the agent must call `code_read` with the returned `path`, `start_line`, `end_line`, and `sha256` to read the actual bounded source excerpt. The standard loop is:

```text
code_search -> code_read -> understand/change -> code_search -> code_read -> validate
```

After edits, search and read the changed symbol again to verify checksum, line range, callers, and tests. The agent must preserve project/session scope and must not allow a caller-supplied `project_id` override. If `code_search` or `code_read` is unavailable, the agent must record the fallback and limitation in the report.

MCP, Bevy-specific guidance, and `rust-port` are not installed as part of this ForgeRust skill set.
