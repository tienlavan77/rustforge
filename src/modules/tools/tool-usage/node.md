# node — Node.js built-in test runner

Run tests on disk inside the server-bound project; dependencies/runtime must already exist.
Chạy test trên disk trong project server đã bind; runtime/dependencies phải có sẵn.

```json
{"action":"test","cwd":"server","files":["tests/math.test.js"],"name_pattern":"addition","concurrency":2}
```

Equivalent: `node --test --test-name-pattern=addition --test-concurrency=2 tests/math.test.js`.

- `action`: required, `test` only.
- `cwd`: optional relative project directory, defaults to `.`. No traversal or symlink escape.
- `files`: optional array, at most 64 relative existing file paths from cwd. Omit for Node automatic discovery; no glob or leading option.
- `name_pattern`: optional string, at most 512 bytes; selects matching test names.
- `concurrency`: optional integer 1–16. Omit to use Node defaults.

Unsupported fields/types return an error with this usage reference. Do not send shell commands,
`-e`, env, executable overrides or watch options. An unsupported Node version returns the real
runtime failure: inspect stderr, do not assume the test passed.

Tests execute as the server OS user, not in an OS sandbox. They may modify files or access the
network. Overlay edits must be committed to disk before testing. Timeout is 30 minutes per call,
not per work/session. Cancellation signals the dedicated process group. Output is bounded at
64 KiB per stream; exit nonzero is test failure, not necessarily misuse. Cleanup evidence
`group_signalled_child_reaped` means the group was signalled and the direct child reaped;
it does not claim every descendant was reaped by ForgeRust. Runtime failure is not retried automatically.
