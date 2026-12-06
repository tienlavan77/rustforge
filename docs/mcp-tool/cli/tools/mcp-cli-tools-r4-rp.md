# ForgeRust MCP CLI Tools — Revision 4 Report

Ngày: 2026-12-06

## R3 confirmation

R3 ghi full regression PASS nhưng chưa có dedicated A/B stdio matrix. R4 bổ sung test subprocess riêng và hạ kết luận R3 cũ về đúng evidence.

## Dedicated A/B fixture

Fixture tạo hai registered temporary projects A/B, ghi `.forgerust/project.json` metadata hợp lệ qua `FileService`, expose `skills_discover` chỉ cho A bằng CLI project exposure command, và giữ B không có exposure.

Expected/observed:

```text
A list có skills_discover       PASS
B list không có skills_discover PASS
A call skills_discover          PASS
B call skills_discover          tool_not_allowed PASS
A/B settings/policy độc lập     PASS
EOF child A/B                    PASS
```

Dedicated test: `mcp_cli_tools_agent_spawn::stdio_project_exposure_isolated_between_a_and_b` — PASS.

## Lifecycle and precedence

- Exposure policy được đọc khi stdio process khởi động.
- Registry/capability policy vẫn là enforcement boundary.
- Client settings không cấp quyền mới.
- Process binding giữ project ID bất biến; request không override project.
- Session refresh live không claim; restart process là contract.

## Full regression

Fresh disposable MariaDB lifecycle, `--test-threads=1`:

```text
238 passed
0 failed
2 ignored
```

Hai ignored tests giữ nguyên lý do fixture/production relation stage trong source/output. Không có fixture `PoolTimedOut`.

## Vendor boundary

- Claude/Codex actual vendor smoke: `NOT AVAILABLE / NOT RUN`.
- Client allow/deny: `UNSUPPORTED / NOT VERIFIED`.
- ForgeRust stdio A/B subprocess: PASS.
- HTTP parity and existing project isolation: PASS in full regression.

## Validation

- `cargo fmt --check`: PASS
- `cargo check --all-targets`: PASS
- Dedicated A/B stdio test: PASS
- MCP stdio tests: PASS
- Full all-target regression: **238 passed, 0 failed, 2 ignored**
- `git diff --check`: PASS

## Status

```text
MCP CLI tool exposure / Revision 4: PASS local
```

Persistent exposure, dedicated A/B stdio list/call enforcement, registry precedence, EOF lifecycle and full regression are verified locally. Vendor client compatibility remains explicitly outside the tested boundary.
