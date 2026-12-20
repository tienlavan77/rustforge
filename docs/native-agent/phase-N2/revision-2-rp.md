# Native Agent — Phase N2, Revision 2 Report

Date: 2026-12-12.

Status: **N2 PASS local / COMPLETED trong phạm vi HTTP loopback, SSE và client cancellation; N3 MCP integration chưa triển khai.**

## Tóm tắt Revision 1

Revision 1 có reqwest/Rustls, endpoint policy, request/content mapping và bounded SSE decoder, nhưng chỉ có offline transport tests. Khi đó chưa có fake HTTP loopback đầy đủ, cancellation lúc headers/body chờ, no-replay/redirect evidence và protocol-order tests.

## Đã triển khai

- Tách native Anthropic thành transport, payload và decoder nội bộ.
- Thêm `Cancellation` awaitable với notify, tránh mất wakeup khi I/O đang chờ.
- `NativeProvider` nhận typed input host tạo; không lấy prompt/transcript từ provider state.
- Endpoint production pin đúng `https://api.anthropic.com/v1/messages`; model allowlist, max_tokens bounded, API version `2023-06-01`.
- Tắt redirect/proxy ngầm/retry; credential header nhạy cảm; không log secret.
- Deadline headers, idle và tổng request độc lập; ping không gia hạn total deadline.
- Payload bounded writer; continuation giữ assistant projection, provider tool ID và tool_result order.
- Decoder kiểm tra message/block lifecycle, index tuần tự, catalog tool, UTF-8/JSON fragmentation, CRLF/LF, ping/unknown, stop chỉ sau message_stop.
- Tool call chỉ phát khi content block đã đóng và arguments JSON hoàn chỉnh.
- Response/body được drop khi cancel, timeout, EOF hoặc lỗi; không có detached reader task.

## Validation

Targeted native tests: **15 passed / 0 failed / 0 ignored**.

Full serial regression:

- **432 passed / 0 failed / 4 ignored**
- **91 suite summaries**
- Disposable schema `forgerust_mcp_test_n2r2_` tạo và cleanup thành công.
- `cargo fmt --all`: PASS.
- `cargo check --all-targets`: PASS.
- `git diff --check`: PASS.
- Không gọi Anthropic API thật, không dùng credential thật, không chạy paid smoke.

Ignored vẫn là các test live/opt-in Claude/Codex và migration cần schema R6 riêng.

## Checksum sau Revision 2

| File | SHA-256 |
| --- | --- |
| Cargo.toml | `1bd883b95605e3b5818013b6bd68525c7a9f90a7bb343a36a7b44ca57bfd2bf8` |
| Cargo.lock | `f52412d4de2ff430b7f27a2cc3ff4df53e8e5b339f50d27f8ca2de8c0d0fd354` |
| src/modules/mod.rs | `652a50cb369820bf8a074a905197e2dd41ded445e779d3cf500fc38e64a2b992` |
| src/modules/agent/mod.rs | `44a27560331a875b3f2bee276615f508dca3d0e27919868215c0e36a43ad32a0` |
| src/modules/agent/contract.rs | `b2ba4f2fb6283aa5d84a81935b73f839eb289327ef5cf62a826108d163bc2789` |
| src/modules/agent/tests.rs | `e7b77c1e4cbcc50fc7c6b53617b2ccec6db0c9ea43bbafa88bba434c699a0376` |
| src/modules/agent/anthropic.rs | `df6e417a643873440d0d7a34c4ec888c122477e1f850b36d9444318d972ac489` |
| src/modules/agent/anthropic/payload.rs | `a884afd042e3f63d6ed331daa2b8b70b48268cd6b7616e1626260aa1cb5b0bea` |
| src/modules/agent/anthropic/decoder.rs | `dfc111b1383c5edd139faf34a701c4e7ad4682a1aae2e989bc71d994b0848ae4` |
| src/modules/agent/anthropic/tests.rs | `0914db905488c737f2f541b394acd0712073708a80f2eb63f8654ae0fffa0f40` |

## Acceptance và bàn giao

Revision 2 đạt yêu cầu transport offline/loopback và client-side cancellation. Chưa làm:

- MCP catalog/authorization/FileService dispatch;
- EditWorkspace overlay;
- orchestration nhiều request/transcript;
- public CLI native;
- live API/auth;
- OpenAI/Codex native;
- Remote CI hoặc commit/push.

Các phần trên thuộc N3–N6 theo kế hoạch. ACP Codex/Claude giữ nguyên routing và acceptance.
