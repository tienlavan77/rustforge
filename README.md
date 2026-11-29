# rustforge

From the repository, install the CLI for your user:

```bash
cargo run --bin forgerust -- install-bin
forgerust --version
```

The command installs to `~/.local/bin/forgerust`. Add `~/.local/bin` to
`PATH` if your shell cannot find it. To update the installed binary, rerun
the first command with `install-bin --force`.
