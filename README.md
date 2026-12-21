# rustforge

Run the development CLI from the repository without replacing the production command:

```bash
cargo build --bin forgerust
./target/debug/forgerust --version
```

Development builds stay in `target/`; `install-bin` refuses development binaries even with
`--force`. Bản dev nằm trong `target/`, không ghi đè CLI production.

For production, use the Rust installer and the [installation guide](docs/relese-update/README.md).
The installer keeps release binaries inside the selected installation directory;
`~/.local/bin/forgerust` is only its launcher.
