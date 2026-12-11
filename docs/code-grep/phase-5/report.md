# Code Grep Phase 5 Report

## Revision 1 — Terminal tool viewer / compact rendering

Status: **PARTIAL — renderer and local integration are implemented; live ACP/Codex/Claude adapter is not connected.**

### Implemented

- Added bilingual renderer module: `src/cli/tool_display.rs`.
- Added compact metadata-first projection for write, edit, patch, delete, read, grep, diff, status, commit, discard and unknown events.
- Added fixed-safe operation labels and path sanitization; absolute, traversal, control and unsafe metadata paths become `[path hidden]`.
- Added control and bidi character sanitization before output.
- Added approved-content policy separate from tool payload; metadata-only, receiving, failed and unknown events do not retain body content.
- Added bounded preview: maximum 3 logical lines, 120 terminal columns per line, 512 UTF-8 bytes after sanitization.
- Added bounded expanded/diff view: maximum 32 KiB and 1,024 lines per retained section.
- Added hidden-line and upstream-truncated indicators without changing the original result.
- Added viewer modes: collapsed, expanded, bounded diff, stale and closed.
- Added keyboard intents: toggle, scroll, PageUp/PageDown, collapse, diff, confirm-intent and close. Confirm only returns an intent; it never commits.
- Added workspace/generation binding invalidation that clears retained content and blocks review until a new event is loaded.
- Added non-TTY compact output with no ANSI and machine-readable mode returning no display bytes.
- Added `examples/tool_preview.rs`, a synthetic fixture viewer with raw-mode TTY handling, resize/reflow, stream simulation, stale simulation and cleanup guard.
- Added `scripts/test-tool-preview.py`, a pseudo-terminal integration harness.
- Added `docs/code-grep/phase-5/guide.md` with usage and adapter limits.
- Added `tests/tool_display.rs` including production FileService staging/commit/discard and checksum preservation.

### Validation

- `cargo fmt --all --check`: **PASS**.
- `cargo check --all-targets`: **PASS**.
- Phase 5 renderer tests: **8 passed / 0 failed / 0 ignored**.
- PTY harness: **PASS** for keys, scrolling, resize, diff, confirmation intent, stale state, receiving stream, non-TTY and machine isolation.
- `mcp_stdio`: **6 passed / 0 failed / 0 ignored**.
- Full all-target run: one first-run failure in `code_read_daemon_process` due a timing-sensitive daemon cache assertion; all other observed targets passed. The failing target rerun serially immediately afterward: **1 passed / 0 failed / 0 ignored**.
- No payload, checksum, staged bytes, commit state or MCP JSON-RPC schema was changed by rendering. The production staging/commit/discard test verifies this through FileService.

### Scope limitations

- Renderer is independent and available to ForgeRust-owned CLI/fixture code.
- Codex, Claude and external ACP clients own their terminal renderer; no live client adapter was available or modified.
- The PTY fixture is synthetic and does not prove live external-agent integration.
- Existing unrelated dirty changes in the worktree were preserved.

Phase 5 remains **PARTIAL** until a real supported client adapter runs tool-result events through this renderer and a stable full aggregate regression is captured without the daemon timing failure.
