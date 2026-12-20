# git

Run an allowlisted Git action in the bound project root.

Actions: `status`, `diff`, `log`, `branch`, `show`, `commit`, `push`.
Read actions are bounded. `commit` takes a bounded message and expected HEAD;
`push` takes the existing `origin`, branch and expected HEAD. Execution follows
the authenticated project registry policy. Do not send a shell command or arbitrary flags.

```json
{"action":"status"}
{"action":"diff","path":"src/main.rs"}
```

On invalid action, path, revision, remote, branch, or missing message, read this
guide and retry with the schema. Output is bounded and includes exit status.

## Parameters / Tham số

```json
{"action":"log","limit":5}
{"action":"show","revision":"HEAD"}
{"action":"commit","message":"fix parser","expected_head":"<40-hex current HEAD>"}
{"action":"push","remote":"origin","branch":"feature/parser","expected_head":"<40-hex current HEAD>"}
```

`commit` commits the existing Git index; it does not stage all working files.
`push` is an ordinary push (no force/delete flags), only to the existing `origin`.
Commit/push require the current HEAD SHA. A mismatch returns `head_changed`.
No extra approval UI is implemented here; existing project/Admin registry
policy is the execution authority. Plan-version approval is separate future work.
Git hooks/credentials follow deployment Git configuration; the tool does not
accept secrets or arbitrary environment variables from the model.
