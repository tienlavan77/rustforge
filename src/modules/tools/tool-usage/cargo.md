# cargo

Run an allowlisted Cargo action in the bound project root.

```json
{"action":"check","bin":"forgerust"}
```

Actions: `fmt`, `check`, `test`, `build`, `clippy`.
The server constructs the real argv. Do not send a command string or arbitrary flags.
Examples include `cargo fmt --all --check`, `cargo check --bin forgerust`, and
`cargo test --test chat_sessions_cli -- --test-threads=1`.

On invalid action, target, test name, or unsupported flags, read this guide and
retry with the schema. Output is bounded and includes exit status.

## Parameters / Tham số

- `fmt`: `check` boolean (true enables `--check`), `all` boolean.
- `check`, `build`, `clippy`: `bin` selects `--bin`; otherwise `target`
  selects `lib`, `bins`, or `all-targets`; `all_features` enables `--all-features`.
- `test`: `test` selects `--test`, `target=lib` selects `--lib`, `filter`
  selects a test filter, `test_threads` is 1–16, `nocapture` enables `--nocapture`.

Only relevant parameters are allowed for each action. Wrong names such as
`command`, `cwd`, `env`, or arbitrary `args` return an error and usage reference.
Run against committed disk content; staged edit overlays are not compiled.
Cargo runs build scripts and test binaries as the server OS user; this is a
project execution boundary, not an OS sandbox. Output is capped at 64 KiB per
stream. Exit nonzero is a real build/test failure, not necessarily wrong usage.
