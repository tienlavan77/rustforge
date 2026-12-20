# Native Agent — Phase N2, Revision 1 Report

Status: **N2 PASS local / COMPLETED trong phạm vi transport offline; bàn giao N3.**

## Tóm tắt trước khi bổ sung

N1 đã hoàn tất contract Anthropic offline: identity/correlation, state transitions, bounded arguments, redacted errors và fake provider; full regression N1 đạt 425 passed / 0 failed / 4 ignored. N1 chưa có HTTP/SSE, API thật, MCP native hoặc CLI routing.

## Đã triển khai

- Thêm `reqwest 0.12` với Rustls TLS, JSON và streaming; cập nhật Cargo.lock.
- Thêm module nội bộ `src/modules/agent/anthropic.rs`.
- Endpoint policy chỉ cho HTTPS `/v1/messages`, chặn credential URL, query, fragment và explicit port.
- Tắt redirect/proxy ngầm; API key chỉ gửi qua `x-api-key`, không log secret.
- Pin `anthropic-version: 2023-06-01`, stream request, bounded `max_tokens`, không retry/replay POST.
- Typed text/tool-use/tool-result blocks và continuation giữ nguyên provider `tool_use_id`.
- SSE decoder bounded: wire 1 MiB, line 64 KiB, 256 events, 8 blocks; xử lý text/tool/stop/message-stop, ping/unknown không dispatch tool.
- Không nối MCP/FileService, CLI native, Claude subprocess hoặc API thật.

## Validation

- Transport + N1 unit tests: **12 passed / 0 failed / 0 ignored**.
- `cargo check --all-targets`: PASS.
- `cargo fmt --all`: PASS.
- `git diff --check`: PASS.
- Full regression: **429 passed / 0 failed / 4 ignored**, 91 suite summaries.
- Disposable schema `forgerust_mcp_test_n2_` được tạo và cleanup thành công.
- Không chạy paid Anthropic API, không dùng credential thật.

## Checksum

| File | SHA-256 |
| --- | --- |
| Cargo.toml | `1bd883b95605e3b5818013b6bd68525c7a9f90a7bb343a36a7b44ca57bfd2bf8` |
| Cargo.lock | `f52412d4de2ff430b7f27a2cc3ff4df53e8e5b339f50d27f8ca2de8c0d0fd354` |
| src/modules/mod.rs | `652a50cb369820bf8a074a905197e2dd41ded445e779d3cf500fc38e64a2b992` |
| src/modules/agent/mod.rs | `44a27560331a875b3f2bee276615f508dca3d0e27919868215c0e36a43ad32a0` |
| src/modules/agent/contract.rs | `e0115cbf427a1c008777288d33e3aca66ddcc055e92675700ed40324004a773b` |
| src/modules/agent/tests.rs | `174cbc3016d39c3973881a0564bbb2c935dba3c44fa051ec7db557f6a14bdf93` |
| src/modules/agent/anthropic.rs | `fca03d629401c929948e0bc495fecd1522f44554af1c608972ba85fd58194df0` |

## Bàn giao N3

N2 PASS trong phạm vi transport offline. N3 có thể nối catalog MCP/FileService. Chưa nghiệm thu fake HTTP loopback đầy đủ, live API/auth, MCP execution, orchestration nhiều request, CLI native, OpenAI/Codex native, Remote CI hoặc commit/push. ACP Codex/Claude giữ nguyên acceptance.