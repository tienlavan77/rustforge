# edit_review

Review the active edit workspace before committing. This tool takes no
arguments and returns the current workspace identifier, generation, SHA-256
fingerprint, and a bounded diff. Pass the returned `generation` and
`fingerprint` unchanged to `edit_commit`.

The review is a guarded snapshot. If another edit changes the workspace after
the review, `edit_commit` rejects the stale generation or fingerprint with
`edit_review_stale`; call `edit_review` again before retrying. The tool does
not write files, commit changes, or discard the workspace.

## Usage

```json
{}
```

## Typical sequence

1. Call `edit_begin`.
2. Stage changes with `write_file`, `edit_file`, `delete_file`, or
   `apply_patch`.
3. Call `edit_review` and retain its generation and fingerprint.
4. Call `edit_commit` with those exact values only after verifying the diff.

The returned diff is bounded for display. The commit guard still validates the
workspace generation and fingerprint against the complete server-side state.
