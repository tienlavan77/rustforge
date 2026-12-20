# edit_discard

## Input

Use only the schema returned by chat MCP. The server supplies the project and active workspace; do not send project IDs, roots, credentials, or host approval fields.

## Output

The result is bounded JSON. Stage operations report workspace state, generation, checksums and a bounded path summary. They do not claim disk commit. `edit_diff` returns the bounded diff for the active workspace; `edit_discard` removes staged state without changing project files.

## Errors

Read the returned error code and usage reference. Common errors are project context required, workspace required, workspace already active, stale checksum or generation conflict, path policy denial, and bounded input/output failure. Retry status or discovery after a stale conflict; never guess a checksum.
