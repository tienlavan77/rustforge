# Phase N6 — Revision 6 Report

Ngày: 2026-12-13.
Plan SHA-256: `48c584c9538aa88ed41253affd1415273eef259efbce38256ba5ae16e33875db`.

**Semantic verifier offline: PASS. Dedicated A/B/C và C-RPC regressions vẫn PASS. Production preflight: PASS. N6: PARTIAL; live A/B/C NOT RUN.**

## Tóm tắt R5

R5 đã PASS probe discard offline sau close, C-RPC admission/revoke/drain/termination receipt, dedicated A/B/C-SSE, preflight binary production và các regression Unconfirmed. R5 còn đánh dấu hai giới hạn: chưa có semantic verifier bounded cho explanation A và chưa có production observation boundary an toàn cho overlay B. Không lặp lại hoặc cộng số liệu R5 vào R6.

## Thay đổi R6

- Thêm `tests/support/native_semantic.rs`: `FactBundle` bounded và `SemanticVerifier` one-pass. Verifier chỉ giữ các cờ fact, cửa sổ tối đa 8 token và cap 256 token; không giữ stdout, prompt, source, tool payload hay credential.
- Verifier yêu cầu đúng phrase có cấu trúc cho symbol, checksum prefix, range và invocation correlation; yêu cầu terminal evidence riêng. Kết quả bounded gồm Pass, MissingFact, MissingTerminal và Overflow.
- Negative matrix kiểm tra thiếu terminal, sai range và output vượt cap; không dùng hash stdout thay cho semantic facts.
- Dedicated native test artifact import verifier để kiểm tra A với facts tổng hợp. Đây vẫn là test-only evidence, không mở env/flag/endpoint trong binary production.
- R6 không đưa DiscardProbe vào production. B production observation vẫn được giữ BLOCKED theo đúng tài liệu vì binary production chưa có host read-only boundary được phê duyệt để phân biệt Absent/PermissionDenied/SessionGone/StorageError/StillPresent.
- C-SSE và C-RPC giữ nguyên phạm vi R5; không ép live DB lock hoặc suy cancellation thành rollback.

## Validation mục tiêu

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --lib native_n6r6_semantic_explanation -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test native_acceptance_harness semantic -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test native_cli_offline` | Exit 0; 3 scenario A/B/C-SSE; harness=false |
| `cargo test --lib native_n6r5_rpc_inflight_cleanup -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n4r2_wrong_reply_keeps_unconfirmed -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n6_cancel_prevents_dispatch_admission -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test native_acceptance_harness native_n6_collector_workspace_cli -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo check --bin forgerust` | PASS |
| `cargo fmt --all --check`, `git diff --check` | PASS |

Không chạy full suite, N4 DB-lock matrix hoặc Remote CI. Warnings dead-code cũ và unused trong harness=false vẫn giữ nguyên, không suppress hàng loạt.

## Production, live và giới hạn

- Binary production mới: `target/debug/forgerust`, SHA-256 `3b817825ca20c6a42f5a2f7ce1401b674b30014fb45021a4ead05a86664ecc48`.
- Dedicated test artifact SHA-256 `a5b8e0e6deb1bdf402a8dff87269642d2e9670f7bdfba275b3bc206437438a6f`.
- Production preflight fail-closed khi thiếu key/config; không inject test provider, pool hoặc overlay probe.
- A semantic verifier hiện chứng minh được bounded logic offline, nhưng chưa được nối vào live production output vì không có redacted facts channel được phê duyệt. Live A vẫn NOT VERIFIED.
- B production post-close observation vẫn BLOCKED; chỉ storage probe cfg(test) được dùng trong dedicated artifact.
- C-SSE/C-RPC chỉ là offline evidence. Live provider request R6: 0; usage/cost: NOT OBSERVED; Remote CI: NOT RUN.
- Không dùng project 10, schema ứng dụng hoặc dữ liệu thật; fixture disposable/root `.forgerust/tmp`. Không commit/push/cài CLI.

**N6 tiếp tục PARTIAL** cho tới khi live A/B/C có semantic, overlay post-close và cancellation evidence đầy đủ trên binary production.

## Hướng dẫn code cho Revision 7

Chi tiết: [Revision 7 — Production evidence boundary và quyết định acceptance](revision-7.md). R6 chỉ PASS semantic verifier trong offline/test artifact; không coi đó là production/live evidence.

1. **A — nối semantic evidence qua boundary redacted:** lập inventory các metadata đã được phép phát ra từ production observer/collector. Nếu có thể tạo `FactBundle` từ tool results đã correlation mà không lưu raw explanation, source, prompt, payload hoặc credential, nối verifier qua channel bounded và test trên binary production. Nếu không có boundary an toàn, ghi `BLOCKED: semantic evidence boundary`; không thêm `--dump-transcript`, debug env, endpoint test hoặc raw stdout mode.
2. **B — quyết định production post-close observation:** khảo sát owner/lifetime/permission của overlay. Chỉ implement read-only capability nếu nó bind đúng project/workspace/session, phân biệt `Absent`, `StillPresent`, `PermissionDenied`, `SessionGone` và `StorageError`, không giữ owner/lease và không mở mutation/commit. Nếu production contract không cho phép, giữ `BLOCKED: overlay post-close evidence`; không đưa `DiscardProbe`/storage handle `cfg(test)` vào release.
3. **C — giữ bằng chứng cancellation độc lập:** không ép live DB/RPC lock. Với whole-flow production, chỉ ghi receipt sau trusted termination hoặc trusted prevention of admission; revoke phải trước drain, mismatch/missing evidence giữ `Unconfirmed`. C-RPC R5 offline không thay C-SSE live.
4. **Artifact và fixture:** build đúng binary workspace, ghi SHA/source manifest/config redaction; fixture project/actor/schema disposable, root `.forgerust/tmp`, A/C read-only và B staged. Không dùng project 10, schema ứng dụng, factory test hay dữ liệu thật.
5. **Acceptance decision:** tách rõ `offline PASS`, `production preflight PASS`, `live PASS`, `BLOCKED`, `NOT RUN`, `Unconfirmed`. Chỉ mở live sau khi operator duyệt gateway/model, `/v1/messages`, dữ liệu gửi, token/timeout, request cap gồm continuation, artifact và budget. Một lượt mỗi ca, không retry; `/v1/responses` là `BLOCKED: protocol mismatch` ngoài N6.
6. **Validation:** chạy test boundary mới và regression bị ảnh hưởng, `cargo check --bin forgerust`, format/diff; không full suite, Remote CI, DB-lock matrix, live provider hoặc commit/push mặc định. Báo cáo chính xác phần production boundary nào đã chứng minh và phần nào vẫn bị chặn.