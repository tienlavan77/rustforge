# npm — Existing project test scripts

Run package.json test scripts in a project-relative directory, without installing packages.
Chạy script test có sẵn trong package.json tại directory thuộc project, không cài package.

```json
{"action":"test","cwd":"ui","args":["--runInBand"]}
```

Equivalent: `npm test -- --runInBand` (Jest example; this is not a Vitest flag).

```json
{"action":"run","script":"test:unit","cwd":"ui","args":["--coverage"]}
```

Equivalent: `npm run test:unit -- --coverage`.

- `action`: required, `test` or `run`.
- `cwd`: optional relative directory, defaults to `.`. Must contain its own package.json.
- `script`: required only for `run`; `test` or a name beginning `test:` that exists in scripts.
- `args`: optional string array (64 items, 1,024 bytes each, 16 KiB total). Passed unchanged after `--`.

Read package.json first to select the correct runner and one-shot flags. Vitest may need `--run`;
Jest supports `--runInBand`. No install/ci/publish/npx, executable/env override or shell command
field. Explicit watch-enable arguments are rejected; scripts themselves can still start watch,
so inspect the script and use cancellation if needed. Npm pretest/posttest and script shell
semantics remain enabled; this is execution as the server user, not an OS sandbox. Dependencies
must already be installed. A missing dependency is a test/runtime failure, not a request to auto-install.

Wrong action/arguments/script returns an error with this usage reference. Read it and correct
arguments before retrying. Exit nonzero and stderr are real test evidence for the agent to inspect.
Each call allows 30 minutes; total work duration is not limited here. Output is bounded at 64 KiB
per stream. Cancel/timeout signals the process group and reports cleanup evidence separately;
`group_signalled_child_reaped` is not a claim of reaping all descendants. Do not automatically
replay a test after disconnect or server restart without checking its recorded outcome.
