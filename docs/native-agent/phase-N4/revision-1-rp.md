# Native Agent — Phase N4, Revision 1 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N4/revision-1.md`.
Plan SHA-256: `4556343b64c7610e9394dc0b22cd843bd535afdddf09b068718b48a4cfeafddf`.

**Trạng thái: runtime N4 và targeted acceptance PASS local; gate xác nhận mọi domain operation đã dừng vẫn PARTIAL khi operation bị kẹt quá hạn drain. Không đánh dấu toàn phase COMPLETED vô điều kiện.**

## Tóm tắt báo cáo trước khi cập nhật

Chưa có `phase-N4/revision-1-rp.md`; đây là báo cáo N4 đầu tiên, không có lịch sử N4 cần ghi đè.

Đã đọc lại báo cáo N3: native transport/bridge đã tích hợp MCP production, authorization/project binding, FileService/index/cache, staged overlay và host approval. N3 đã PASS local với 440 passed / 0 failed / 4 ignored trong lượt full lịch sử. N3 chưa có orchestrator; test continuation điều khiển các request bằng tay, cancellation sâu của operation vẫn ngoài phạm vi khi đó. Số liệu N3 không được dùng làm acceptance N4.

Yêu cầu mới của người dùng và mục 4 của plan được áp dụng: **chỉ chạy targeted tests cho phần thay đổi; không chạy full project suite**, không tắt incremental, không cargo clean, không chạy hai filter rộng chồng nhau.

## Đã triển khai

### Runtime và terminal outcome

- Thêm `TurnRunner` nội bộ cho một turn, có thể gồm nhiều provider request; exclusive mutable owner ngăn hai run đồng thời trên cùng session.
- `text_only()` dùng NativeSession không project/MCP binding. `integrated()` nhận ownership của NativeBridge N3 đã được host authorize.
- `run()` nhận prompt host, bounded Tokio mpsc sender, Cancellation và TurnBudget; không tự tìm provider config, MCP declarations, hooks, plugins hoặc filesystem root.
- Text chỉ được gửi sau khi session/bridge đã kiểm tra correlation và quota. Channel send cũng chịu cancel, deadline và receiver-disconnect; không để backpressure giữ turn vô hạn.
- Outcome phân biệt Completed, Cancelled, TimedOut, OutputDisconnected và Failed với NativeError hữu hạn. EOF thiếu terminal, unsupported/malformed stop, sai correlation và lỗi protocol không thành công kể cả đã phát partial text.
- Completion chỉ được chấp nhận cùng `completed_projection()` đã qua message-stop guard của transport. Cancel đến sau khi terminal completion đã được nhận không đổi outcome đó.
- Không spawn provider reader/tool worker từ orchestrator. Không thêm persistence transcript hoặc fallback ACP.

### Nhiều vòng tool

Entry point runtime tự làm toàn bộ vòng:

```text
host request -> provider stream -> correlated events
-> validated complete tool message -> budget reservation
-> NativeBridge production dispatch
-> original provider-ID tool results -> continuation
-> renewed request ID within the same turn -> repeat
```

- Dùng lại N2 MessagesRequest/ContentBlock và N3 NativeBridge/NativeSession, không tạo dispatcher/catalog/client thứ hai.
- Không dispatch ToolCall đang dở; chỉ chạy batch sau terminal tool-use và completed projection.
- Batch tuần tự, authorization vẫn được bridge kiểm tra trước từng invocation.
- Tool errors đã redact được phép đi tiếp bằng is_error; correlation, quota, cancel, expiry hoặc session failure dừng turn. Không retry/replay batch do lỗi mạng.
- Tool results được project bằng correlation của request gốc trước khi tạo continuation; request mới lấy từ continue_turn.
- Giữ assistant block order, original tool_use_id và result order.
- Runtime không có commit capability. Successful staged turn giữ bridge/workspace trong runner để trusted host review/approve qua HostEditControl riêng; explicit close thu hồi staging.

### Quota tổng và deadline

TurnBudget giới hạn riêng:

| Budget mặc định | Giá trị |
| --- | ---: |
| Provider requests | 8 |
| Reserved/admitted invocations | 32 |
| Tổng byte history qua các request | 8 MiB |
| Tổng tool-result content | 1 MiB |
| Events toàn turn | 256 |
| Event payload toàn turn | 1 MiB |
| Text output toàn turn | 64 KiB |
| Deadline turn tuyệt đối | 120 giây |
| Cleanup deadline riêng | 10 giây |

Counter invocation là số call đã reserve/admit cho batch, không phải bằng chứng mọi call đó đã thực thi nếu batch bị hủy.

- Dùng checked_add/checked_mul; quota không reset sau continuation.
- MessagesRequest.wire_bytes đo qua serializer bounded production, có reservation bảo thủ cho overhead tên model/token.
- Trước dispatch phải còn request slot, invocation budget, result budget và history budget cho continuation.
- Dành worst-case escaped result bytes trước mọi side effect. Đây là reservation bảo thủ: batch lớn có thể bị từ chối ngay cả khi result thực tế dự kiến nhỏ; không dispatch trước rồi mới phát hiện thiếu chỗ cho continuation.
- Giữ nguyên quota per-event/request của N1/N2 và schema/current/checksum guards của các tool production.

### Cancel, drop và cleanup

- Cùng Cancellation và một deadline tuyệt đối đi qua provider waits, SSE, output waits và bridge dispatch.
- Cancel/deadline đã được quan sát chặn request/operation tiếp theo; lỗi vẫn giữ primary outcome trong TurnReport.
- NativeConnection ghi nhớ JSON-RPC ID đang chờ. Khi bị ngắt giữa invocation, close cố drain **một response của chính operation đó**, tối đa 2 giây, rồi đóng/join BoundMcpSession. Không gửi lại request.
- Nếu nhận được response đúng ID, có evidence operation production đã trả về trước cleanup. Đây là join/drain, không phải rollback hoặc cưỡng chế dừng operation.
- Nếu drain timeout, framing/transport lỗi hoặc owner cleanup không xác nhận được, giữ trạng thái Unconfirmed. NativeBridge không được biến lỗi cleanup trước đó thành Closed chỉ vì lần close sau idempotent.
- ActiveTurn RAII guard xử lý host drop future: synchronous revoke, bỏ queue/staging và chặn reuse. Không spawn task cleanup vô chủ; runner vẫn sở hữu handle cho explicit close/join.
- Cleanup timeout cũng giữ guard armed để quyền review/commit bị thu hồi đồng bộ trước khi trả report Unconfirmed.
- Success giữ staging để host review. Error/cancel/drop không implicit commit và không chuyển staging sang phiên khác.

## File thêm/sửa

| File | Nội dung |
| --- | --- |
| `src/modules/agent/orchestrator.rs` | TurnRunner, TurnStream, TurnBudget/Counters, Outcome/Cleanup, RAII guard và loop |
| `src/modules/agent/orchestrator/tests.rs` | Fake stream deterministic cho correlation, completion/cancel race và backpressure |
| `src/modules/agent/anthropic/tests/n4.rs` | Fake HTTP + real MCP runtime acceptance, quota/cancel/disconnect/drop |
| `src/modules/agent/anthropic/tests.rs` | Nối test module N4 |
| `src/modules/agent/anthropic/payload.rs` | Bounded wire-size accounting |
| `src/modules/agent/bridge.rs` | pending_count, synchronous revoke, giữ lỗi cleanup; cfg(test) batch barrier |
| `src/modules/mcp/agent_session/native.rs` | Pending reply tracking, bounded drain, revoke và uncertain cleanup |
| `src/modules/agent/mod.rs` | Nối orchestrator nội bộ |

Summary file và function docs mới/sửa viết Anh–Việt. Không sửa dispatcher chung, ACP routing/runner/broker/tests, public CLI route, Cargo dependencies hoặc migration trong N4. Dirty/untracked có sẵn từ ACP/N1–N3 được giữ nguyên.

## Test evidence

Các test mới đều gọi entry point `TurnRunner::run`; fixture không tự điều phối begin/receive/dispatch/continue thay runtime.

### Nhiều vòng production

`native_n4_multiround_staged_runtime` kiểm tra:

1. Request 1: write_file tạo overlay qua MCP production.
2. Request 2: file_read rồi edit_diff qua MCP; request continuation chứa result của write_file.
3. Request 3: provider nhận result đọc source staged và diff đúng ID/order rồi kết thúc bằng text.

Assert runtime requests=3, reserved invocations=3, disk vẫn original, staged content đọc lại đúng và HostEditControl còn review được sau success. Explicit close sau review thu hồi workspace.

### Protocol và quota

- Complete text đúng thứ tự; truncated/unsupported terminal fail sau partial output.
- direct_text_only gửi tools=[] và chặn tool call.
- Sai request correlation không phát text.
- Projection không hoàn chỉnh không biến stop label thành success.
- Cancel muộn sau accepted completion không đổi Completed.
- Hết request/invocation/history/result/event/output quota chặn request, batch hoặc output tương ứng.
- Request budget giữ qua continuation: tool-error round đầu có is_error/redacted diagnostic, batch mutation round sau bị chặn, không gửi request thứ ba.
- Không dispatch message tool thiếu message_stop; disk không đổi.

### Cancel và cleanup thật

- Barrier HTTP xác nhận request đã đến server trước cancel ở headers/body; socket EOF được fake server xác nhận.
- Deadline hết hạn khi HTTP đang chờ cho TimedOut; disconnect output cho OutputDisconnected.
- Deterministic fake stream báo second-delta polling, assert capacity-one output đã có first delta trước cancel/disconnect; không dùng sleep để đoán backpressure.
- cfg(test) barrier sau response MCP đầu tiên kiểm tra cancel giữa batch: operation thứ hai không chạy và không có continuation.
- In-flight MCP test giữ WRITE lock trên bảng projects **của disposable schema**, rồi đọc processlist để xác nhận query FileService production đã vào MariaDB và đang chờ lock. Chỉ sau barrier đó mới cancel.
- Nhả lock trong cleanup window: response được drain, report Cancelled + Closed, không chạy mutation sau, không gửi request mới.
- Giữ lock quá window: report Cancelled + Unconfirmed. Fixture chỉ nhả lock sau khi runtime trả, rồi chờ controller/server và cleanup tài nguyên fixture. Không claim query đã bị runtime kill.
- Host drop run future khi HTTP chờ: overlay đã tạo trước đó bị revoke, disk giữ nguyên, socket EOF; runner.close được awaited sau drop.

### Lệnh và số liệu source cuối

| Lệnh | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| `cargo test --lib native_n4_ -- --test-threads=1` | **13** | **0** | **0** |
| `cargo test --lib native_failed_turn_drops_queued_mutation -- --test-threads=1` | 1 | 0 | 0 |
| `cargo test --lib native_http_mcp_continuation_preserves_provider_id -- --test-threads=1` | 1 | 0 | 0 |

Hai regression N3 được chọn vì N4 có thay đổi bridge lifecycle/cleanup và dùng continuation. Không chạy full N3, ACP hoặc các suite không liên quan.

- `cargo fmt --all`: PASS.
- `cargo fmt --all --check`: PASS.
- `git diff --check`: PASS.
- `cargo check --all-targets`: PASS; đây là compile check, không chạy test toàn dự án.
- Giữ incremental Cargo mặc định, cùng target directory. Không cargo clean, không CARGO_INCREMENTAL=0.
- Trong quá trình code đã chạy các lát hẹp text (2 pass), multiround (1 pass), limits (3 pass), cancel (3 pass rồi 5 pass sau bổ sung). Những số liệu trung gian không cộng vào kết quả 13 của source cuối.
- `cargo test --all-targets` / full project regression: **NOT RUN theo yêu cầu**.
- Live Anthropic, paid API, Remote CI và commit/push: **NOT RUN / ngoài phạm vi**.
- Warnings còn có sẵn: find_by_slug, code cache inserted_at, unused variables/mut trong test cũ và dependency rpassword; không làm yếu lint hay bỏ test.

Log source cuối: `.forgerust/tmp/native-n4-acceptance-34fc41c8a99c498781540c237b04ec30/`, gồm n4.log, n3-queue.log, n3-continuation.log.

## Tài nguyên và boundary

Native tests dùng Fixture tạo schema UUID riêng, chạy migrations, ghi metadata/source qua FileService, remove root qua FileService, đóng pool rồi drop đúng schema của fixture. Base connection chỉ là connection để tạo disposable schema; không migrate hoặc xóa dữ liệu ứng dụng. Không dùng wildcard DROP.

Targeted runs cuối đặt TMPDIR/TMP/TEMP dưới `.forgerust/tmp`. Các fixture project roots cũng thuộc `.forgerust/tmp`. Table lock nằm trên schema fixture và đã UNLOCK; controllers/server tasks trong test đều được await. Query kiểm tra sau cùng trả `native_fixture_schemas_remaining: []`. Không dừng worker/server người dùng.

Runtime không gọi filesystem trực tiếp và không có authority commit; tool path vẫn MCP -> FileService/index/EditWorkspace production.

## Source snapshot và search evidence

HEAD nền `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`, branch `ci/phase3-search-validation`. Tree vẫn dirty/untracked; không commit/push.

Đã dùng code_search/include_related -> code_read(expected_sha256) cho bridge/payload/stream trước thay đổi và orchestrator, native connector, multiround/in-flight tests sau thay đổi. Các related arrays trả rỗng; không suy caller/callee từ tên. Các impl method không được index riêng được đọc bằng file_read qua FileService; không coi candidate symbol ContentBlock là evidence cho method wire_bytes.

| File | SHA-256 source cuối |
| --- | --- |
| `src/modules/agent/orchestrator.rs` | `4ee2dcbed46d07bbf2db04a3bfc926d8a3d0c94864d67d1eb226c737ec05cf79` |
| `src/modules/agent/orchestrator/tests.rs` | `44372d43b9c13f25150d6ebce38c57d728bb9fec662aaa9ea6032ce903e31324` |
| `src/modules/agent/bridge.rs` | `e2c33f22b05e6328187407d4c2fb098149dbbba7a5fe10d5704285f1359e9f5f` |
| `src/modules/mcp/agent_session/native.rs` | `0bbf1e7515c0cf64ade495464142e90e83ea47b9a87ab44b322f14c485a6510c` |
| `src/modules/agent/anthropic/payload.rs` | `0fafa9a70ae52fe541f1f19f40675979ae5b284e3520aee8ac304b715a8cc756` |
| `src/modules/agent/anthropic/tests/n4.rs` | `012903e857a2f723d81ec44ab1e46f3d425f33e1ad1298f130230221f7f59ae1` |
| `src/modules/agent/anthropic/tests.rs` | `2c9bc7a74495b8d83c99ec2d406312da8addd00a697bd33231eca50e405f0693` |
| `src/modules/agent/mod.rs` | `3372d5ef8ba57a09a92d7736681b7c55a08eccd4034174561c0f362096b43b10` |

Dispatcher `src/modules/mcp/server.rs` giữ SHA `83a2286b8f27f16eb38e266e17db6439fd62bbe656e58998281cd509dfedc94e`; approval core `agent_edits.rs` giữ SHA `dc2b2c04f80f8ab46e691ac5ae2b85c363b5ae3b8d037cfcb927cc5a7f11a1ee`. Không cần ACP regression vì N4 không đổi các đường chung đó hoặc ACP endpoint owner.

## Nghiệm thu, giới hạn và việc còn lại

| Gate | Kết quả |
| --- | --- |
| Runtime entry point tự điều phối nhiều request/batch | PASS local |
| Correlation, ordering, quota tổng và no replay | PASS local |
| Cancel/deadline/output disconnect/drop | PASS local |
| Staged success giữ host review, lỗi không implicit commit | PASS local |
| Cleanup phiên/overlay và in-flight operation có response trong drain window | PASS local |
| Bảo đảm mọi domain operation đã dừng khi quá hạn drain | **PARTIAL / chưa xác nhận** |

Gate cuối chưa được phép đánh dấu PASS: SQLx/database query đang bị khóa hoặc I/O domain lâu hơn drain window không có cooperative cancellation/join receipt chung. Đóng TCP, abort task hoặc bỏ future không chứng minh side effect đã dừng. Runtime đã chặn reuse, thu hồi staging, giữ primary failure và báo Unconfirmed; không retry hoặc claim rollback.

Để đóng hoàn toàn gate này cần bổ sung operation-scoped cooperative cancel/join hoặc completion receipt ở domain tool/FileService/database boundary, rồi kiểm chứng các trường hợp stuck/mutating operation. N4 hiện xác nhận join của response đã hoàn thành và hành vi fail-closed khi chưa xác nhận, không cung cấp cơ chế cưỡng chế dừng mọi domain I/O. Đây là giới hạn thực tế, không phải thiếu quyền MariaDB hoặc thiếu credential provider.

Không claim hoàn tất CLI native N5, live provider N6, Remote CI N7, OpenAI native hay Claude Code parity.
