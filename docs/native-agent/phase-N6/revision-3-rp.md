# Phase N6 — Revision 3 Report

Ngày: 2026-12-12.
Plan SHA-256: `4c4c13544d30a4bc68305b4982c8fb5f5afa2b612cfe8cd5a99072e9c5fe229e`.

**Collector và signal harness: PASS offline trong phạm vi kiểm tra dưới đây. Toàn bộ harness nghiệm thu/N6: PARTIAL; live A/B/C NOT RUN/BLOCKED.**

## Tóm tắt R2 trước khi bổ sung R3

R2 thêm observer opt-in, mặc định tắt, metadata bounded trên stderr; 8 test mục tiêu PASS và build workspace. Request live R2 là 0. Smoke R1 qua gateway không chứng minh A/B/C và không chuyển PASS sang artifact mới.

R2 chưa có collector, child SIGINT harness, server admission/revoke evidence hoặc overlay/disk snapshot live. R3 bổ sung collector và kiểm thử offline; không gọi lại smoke. Operator trước đó trả lời không cần live, chưa có phê duyệt riêng về gateway/model, fixture/tool data và ngân sách A/B/C.

## Triển khai

### Collector tái sử dụng

File mới `tests/support/native_collector.rs`:

- Đọc stdout/stderr đồng thời bằng tokio select; không lưu stdout/transcript, chỉ giữ số byte.
- Giới hạn tổng hai pipe 256 KiB, dòng stderr 4096 byte, tối đa 512 event, deadline do harness cấp.
- Chỉ parse prefix `native_observer `; schema đúng bốn trường sequence/event/tool/ok. Kiểm tra sequence liên tiếp, vocabulary event/tool compile, boolean result đúng vị trí. Không giữ diagnostic lạ hoặc payload.
- Malformed JSON, schema/sequence sai, truncated line, overflow, `native_observation_incomplete`, cleanup Unconfirmed và timeout đều làm collector lỗi.
- Completion predicate cần end_turn → session_closed → pool_closed và exit thành công; không coi stdout hoặc riêng session_closed là completion.
- Cancel predicate cần signal thật đã gửi, exit không thành công, text_delta → cancel_signal → session_closed → pool_closed, không có end_turn. Đây là predicate metadata, không tự chứng minh server admission/receipt.
- Không gửi signal nếu metadata đã có terminal hoặc child đã kết thúc.
- Chỉ gửi SIGINT tới PID của child chưa reap do harness đang sở hữu; không nhận PID tùy ý từ caller. Không dùng sleep làm trigger.
- Await child trong budget. Khi collector lỗi/timeout, kill và await đúng child sở hữu; kết quả vẫn lỗi, không nâng thành Closed.
- Request event cũ vẫn chỉ là attempt trước provider.open; collector không đổi thành số HTTP request thực gửi.

### Các test

`tests/native_acceptance_harness.rs` có bốn ca:

1. Collector từ chối malformed, sequence sai, incomplete, Unconfirmed, truncated và quá dài; thiếu terminal không PASS; terminal thắng trước delta không signal.
2. Hai pipe duplex đồng thời với stdout lớn hơn capacity pipe: không deadlock, không giữ text.
3. Chạy **binary CLI workspace thật** với cấu hình giả không có key, observer bật; preflight thất bại, không mạng và không tính completion.
4. Child Python tổng hợp phát event và chờ signal: xác minh ownership/SIGINT/reap của collector. Đây chỉ là self-test harness, không phải evidence native runtime.

Trong `src/modules/agent/anthropic/tests/n5.rs`:

- Tái sử dụng collector để parse metadata do observer thật sinh từ HTTP/SSE loopback + native CLI dispatcher + production BoundMcpSession trên schema disposable.
- Giữ assert code_search, code_read/checksum, file_read range, tool_use_id continuation, staging, overlay readback và disk không đổi.
- Collector cố ý không coi run_prepared riêng lẻ là whole-CLI completion vì chưa có pool_closed. Lượt phát triển ban đầu từng assert sai rằng đủ completion; đã sửa assertion để giữ đúng tiêu chí, không thêm cleanup event giả.
- Thêm `native_n6_runtime_child_sigint`: parent chạy unit-test binary child sở hữu, child dùng production native bridge/runner/CLI run_prepared, fixture MariaDB disposable và provider HTTP/SSE loopback.
- Server loopback test giữ stream pending sau text delta; collector nhận **delta thật qua decoder/state machine** rồi gửi SIGINT. Runtime dùng tokio ctrl_c thật, kết quả native_cancelled, session close await, socket server EOF, checksum disk không đổi, fixture/root/schema cleanup await, rồi pool_closed và child exit khác zero.
- Pending stream chỉ nằm trong test server; không thêm latch hoặc loopback endpoint override vào production CLI.
- Ca này là **SIGINT vào native runtime child test**, không phải PTY hay tương tác terminal; không claim chạy binary CLI production hoàn chỉnh cho provider loopback.

Không sửa production transport/decoder/auth/model policy, observer hay ACP. Không thêm endpoint test vào binary CLI production. Không thay FileService/overlay/commit, không tăng quyền/deadline, không chạy query lock N4.

## Fixture và cleanup

Dùng lại Fixture native: schema unique disposable, actor active/Admin theo admission hiện tại, root dưới `.forgerust/tmp`; không dùng project 10 hoặc user của database ứng dụng.

Loopback đọc/staging seed qua FileService, index bằng parser + repository production, checksum symbol hiện hành; không chèn symbol/graph row trực tiếp. Readback overlay được đối chiếu nội dung, disk được đọc riêng bằng FileService host. Fixture cleanup await cả khi assertion bị catch_unwind.

Child signal seed file tổng hợp qua FileService, không gọi tool trong stream test; xác minh disk unchanged trước cleanup. Child tự đóng session/server và dọn fixture trước exit. Không có invocation in-flight cần suy receipt. Tuy nhiên absence của bridge event không được báo như evidence gate admission server.

## Giới hạn còn thiếu

- Chưa có whole-flow A/B/C từ **binary CLI production** tới fake provider cùng project fixture. Binary CLI được test offline preflight; native tool flow và signal dùng dispatcher/run_prepared trong unit-test harness.
- Chưa bổ sung event trusted ở server admission/revoke, local invocation mapping hoặc FileService overlay range/SHA observation cho live. Không dùng bridge_call_authorized làm server admission.
- Chưa có whole-flow no-new-admission-after-revoke proof hoặc receipt test mới. Không claim C toàn bộ chỉ từ predicate collector.
- Chưa có collector live xác minh explanation semantics, tool-ID mapping, overlay SHA và disk snapshot độc lập. Assert payload nằm trong test memory, không log raw payload.
- Actor/project validation cho live không chạy trong R3; không đọc/dump file credential hoặc đổi cấu hình runtime thật.

Các tiêu chí thiếu vẫn để PARTIAL, không bỏ tiêu chí hay thay bằng event count.

## Validation mục tiêu

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --test native_acceptance_harness -- --test-threads=1` | 4 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n5_cli_dispatch_integrated -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n6_runtime_child_sigint -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo check --bin forgerust` | PASS |
| `cargo build --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

**Tổng chốt: 6 passed / 0 failed / 0 ignored.** Không cộng lượt test chạy lặp hoặc ca assertion lỗi đã sửa. Production CLI/lifecycle không thay semantics nên không chạy cả target agent_native_cli hoặc N4 lock matrix. Không chạy full suite.

Hai warning dead-code cũ ở ProjectRepository và CodeCacheEntry vẫn hiện; không che hoặc sửa ngoài phạm vi.

## Live results và consent

| Ca | Offline R3 | Live R3 |
| --- | --- | --- |
| A: tìm/đọc/giải thích | Tool/result/range/checksum trong loopback được assert; whole-CLI/live harness còn thiếu | NOT RUN / BLOCKED |
| B: stage/readback/disk | Loopback production MCP đối chiếu overlay và host disk unchanged | NOT RUN / BLOCKED |
| C: delta → SIGINT → cleanup | Owned native test child có delta thật và cleanup; server admission/full CLI evidence còn thiếu | NOT RUN / BLOCKED |
| N6 | PARTIAL | Không đủ A/B/C để PASS |

HTTP gửi tới provider live trong R3: **0**. Không lặp smoke R1. HTTP loopback test không phải gateway/first-party evidence. Usage/chi phí live: **NOT OBSERVED**, không suy từ output/token cap. Gateway mục tiêu giữ protocol Anthropic Messages, endpoint HTTPS /v1/messages, x-api-key, API version 2023-06-01; model/endpoint thật không được probe. OpenAI/Codex Responses ngoài phạm vi.

Không có project/schema/actor live mới. Fixture offline của các test chốt được cleanup bởi owner trước kết thúc; không dọn wildcard schema, không kill worker/project khác.

## Source và artifact

HEAD: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`.
Workspace dirty/untracked; HEAD không đại diện exact source build.

Binary CLI workspace đã build: `target/debug/forgerust`.
SHA-256: `f19aa8eb7012bbfb5e8a3be271264b81745b407aecfc26965971efe41e8353c9`.

Production binary hash giống R2 vì R3 chỉ thêm/sửa test harness; không chuyển evidence smoke R1 sang artifact này. Native SIGINT child chạy unit-test binary do cargo build từ test source R3, không phải installed CLI.

Manifest `revision-3-source-manifest.json` ghi 44 source/test/Cargo modified/untracked so với HEAD; checksum đọc qua FileService. Đã dùng code_search/include_related → code_read SHA trước và sau thay đổi; một số method helper đọc qua file_read vì index không có symbol riêng. Re-check test collector/SIGINT có stale_against_index=false. Code mới có summary/function comments Anh–Việt.

## Hướng dẫn code cho Revision 4

R3 đã hoàn thành collector và regression offline trong phạm vi báo cáo, nhưng chưa hoàn thành whole-flow/evidence của N6. Revision 4 phải nối các boundary còn thiếu mà không nới quyền hoặc đổi transport:

1. Thêm **test-only transport seam** để chạy binary CLI/native route với provider loopback; seam không được mở trong production CLI, không đổi endpoint/auth/decoder và không ảnh hưởng route ACP.
2. Dùng fixture project disposable qua FileService + parser/index production, rồi chạy whole-flow A/B từ CLI đến `BoundMcpSession`; collector phải đối chiếu tool/result correlation, symbol SHA/range, overlay readback và disk snapshot độc lập.
3. Bổ sung evidence trusted tại dispatcher admission/revoke và invocation receipt/correlation. `bridge_call_authorized`, event count hoặc TCP EOF không đủ để chứng minh admission, no-new-admission-after-revoke hay `Closed`.
4. Giữ ca C với delta thật → signal thật → cancel; phân biệt terminal thắng trước signal. Revoke trước drain, receipt theo invocation; thiếu bằng chứng thì trả `Unconfirmed`, không ép thành PASS.
5. Chỉ thêm test hẹp theo boundary bị sửa. Chạy `cargo check --bin forgerust`, format và diff check; không chạy full suite, Remote CI, cài CLI hoặc live provider. Live A/B/C chỉ mở sau consent riêng về gateway/model, dữ liệu tổng hợp, request/token/timeout và budget.

Không làm lại N4 statement-deadline/lock matrix, không thêm OpenAI/Codex Responses vào N6, không log secret/raw payload và không tự retry live.

Full suite, Remote CI, cài lại CLI, commit/push và provider live: **NOT RUN**.
