# Native Agent — Phase N4, Revision 1: Vòng lặp agent, hủy và dọn phiên

**Trạng thái: PLANNED.** Theo [báo cáo N3](../phase-N3/revision-1-rp.md), native bridge đã qua nghiệm thu local: fake Anthropic HTTP/SSE → MCP `forgerust` production → FileService/index/overlay → `tool_result` đúng ID. Test N3 điều khiển hai request bằng tay; N4 đưa luồng đó vào runtime và kiểm chứng nhiều vòng tool liên tiếp. Kết quả full suite ghi trong báo cáo N3 là evidence lịch sử, không phải lệnh phải chạy lại cho N4.

## 1. Phạm vi

- Thêm orchestrator Rust nội bộ cho backend native Anthropic: nhận prompt do host cung cấp, điều khiển một turn có nhiều provider request, phát text theo thứ tự, chạy batch tool và trả terminal outcome rõ ràng.
- Dùng transport N2 và bridge N3. Không cần Claude Code CLI, ACP adapter, Node.js hay `anthropic-sdk-rust`. Không mở CLI native (N5), không gọi API thật (N6), không chạy Remote CI (N7). ACP Codex/Claude giữ nguyên, không fallback giữa native và ACP.
- Chỉ gọi catalog ForgeRust đã bind theo profile; đọc qua index/cache hoặc FileService, sửa qua EditWorkspace overlay. Không discovery server/hook/plugin ngoài, không truy cập filesystem trực tiếp và không cấp commit capability cho model.

## 2. Điểm nối source

- `src/modules/agent/contract.rs:365`: `NativeSession` sở hữu trạng thái và correlation, không giữ payload. `NativeProvider` tại dòng 626 mở stream từ request/input và `Cancellation`; giữ transport không biết cách dispatch tool.
- `src/modules/agent/bridge.rs:21`: `NativeBridge` sở hữu session, catalog và hàng đợi. Tái sử dụng binding, authorization và dispatch của N3; không thêm MCP client/catalog thứ hai.
- `src/modules/agent/anthropic/tests/native.rs:7`: `native_http_mcp_continuation_preserves_provider_id` là mẫu fake HTTP + production MCP. Test hiện điều khiển `begin_turn`, `receive`, `dispatch`, `continuation`, `continue_turn` thủ công; test N4 phải gọi entry point orchestrator thay vì lặp lại các bước đó trong fixture.
- `src/modules/agent/bridge/tests.rs:777`: giữ regression `native_failed_turn_drops_queued_mutation` nếu sửa turn lifecycle hoặc queue.

Trước khi code, xác minh symbol và caller/test bằng `code_search(include_related=true)` → `code_read(expected_sha256)`; làm lại với checksum mới sau khi sửa. Related graph ở các lookup lập kế hoạch trả rỗng; không suy quan hệ chưa xác minh. Giữ module/function docs Anh–Việt theo skill ForgeRust.

## 3. Triển khai theo lát nhỏ

### A. Turn runner và terminal outcome

Thêm module nội bộ, ví dụ `src/modules/agent/orchestrator.rs`. Bắt đầu với đường text-only bằng fake provider. Giữ một turn active trên một session. Tạo input đã kiểm tra giới hạn và lấy request ID từ state machine, không từ model; mỗi continuation có request ID mới, cùng session/turn. Chỉ phát text sau khi event được kiểm tra correlation và quota. Sink/output cần có backpressure có giới hạn và không giữ turn vô thời hạn sau cancel hoặc disconnect.

Chỉ báo completed khi stream kết thúc hợp lệ với `end_turn`. Phân biệt canceled, timed out, provider/protocol error, quota exceeded và output disconnect. EOF thiếu terminal frame, response malformed hoặc stop reason không hỗ trợ không được chuyển thành completed hay kích hoạt tool dispatch. Nếu đã phát partial text, vẫn trả terminal failure chính xác.

### B. Nhiều vòng tool trong cùng turn

1. Mở stream và chuyển event đã parse cho session/bridge, giữ assistant projection đúng thứ tự block.
2. Chỉ dispatch khi nhận terminal `tool_use` hợp lệ **và** transport xác nhận message hoàn chỉnh. Tool call đến giữa stream chưa được phép chạy.
3. Dispatch batch tuần tự qua `NativeBridge`; không bỏ qua kiểm tra quyền giữa các operation. Một lỗi tool đã redact có thể được trả thành `is_error` theo contract; lỗi correlation, cancellation, quota hoặc lỗi làm session không còn hợp lệ phải dừng turn, không gửi continuation.
4. Project kết quả bằng correlation của request gốc. Giữ nguyên `tool_use_id`, thứ tự assistant blocks và thứ tự tool results; tạo continuation bằng API payload N2/N3 rồi gọi `continue_turn`. Không gửi lại batch do lỗi mạng hoặc dùng request từ turn cũ.
5. Lặp tới terminal outcome. Host đặt quota tổng trên số provider request/vòng tool, số invocation, byte lịch sử và kết quả, event/output và deadline của cả turn. Giữ quota per-request của N1/N2; không reset quota tổng ở continuation. Kiểm tra bằng phép cộng có kiểm soát trước khi dispatch batch, tích lũy hoặc mở request tiếp; không dispatch batch nếu không còn budget cho continuation. Không thêm persistence hội thoại tự động trong N4.

### C. Cancellation và quyền sở hữu cleanup

- Dùng cùng `Cancellation` có wakeup và một deadline tuyệt đối cho turn; chuyển xuống provider HTTP/SSE và MCP dispatch. Kiểm tra trước request đầu, trước mỗi invocation, giữa batch, trước continuation và trong khi chờ I/O hoặc output. Chốt quy tắc race: sau khi nhận cancel/deadline thì không bắt đầu operation/request mới; event muộn không được hồi sinh turn. Sau terminal completion không đổi kết quả vì cancel đến muộn.
- Khi cancel/timeout lúc tool đang chạy, không coi việc drop future phía client là bằng chứng domain đã dừng. Dừng chờ kết quả, ngăn reuse connection đang dở, chặn tool còn lại và continuation; đóng/revoke session theo contract, đợi cleanup resource được sở hữu với thời hạn riêng. Xác minh production operation có hỗ trợ cooperative cancel/join ở đâu. Nếu không có bằng chứng đã dừng, ghi rõ giới hạn hoặc cleanup chưa xác nhận, không claim rollback hay tác vụ đã kết thúc. Không retry operation để xử lý trạng thái không rõ.
- Xóa pending queue/payload khỏi turn lỗi; không ngầm mang staging sang phiên khác. Khi turn thất bại hoặc bị hủy, không publish approval mới, thu hồi quyền review/commit của phiên đóng và dọn staging theo lifecycle N3. Không implicit commit trong bất kỳ terminal path nào. Khi staged turn thành công, giữ workspace cho host review trong phiên còn hiệu lực hoặc bàn giao ownership rõ ràng; không đóng session sớm làm mất diff. Host vẫn revalidate scope, expiry và checksum khi approve/commit theo N3.
- Không spawn detached provider reader hoặc tool worker. Nếu runtime tạo task, có owner/handle, đường cancel và join; cleanup không thay thế primary failure bằng success. Log chỉ phase/outcome/counter cần thiết, không secret, transcript, raw DB error hay credential.

## 4. Test hẹp theo phần vừa code — không chạy full suite

Đặt prefix `native_n4_` cho test mới; các lệnh dưới đây với tên mới chỉ chạy sau khi đã tạo test. Kiểm tra output có đúng test mong muốn, không tính `0 tests` là PASS.

| Lát vừa sửa | Lệnh mục tiêu | Phải chứng minh |
| --- | --- | --- |
| Turn runner | `cargo test --lib native_n4_text` | Text đúng thứ tự, đúng terminal, EOF lỗi không thành công. |
| Nhiều vòng tool | `cargo test --lib native_n4_multiround -- --test-threads=1` | Fake HTTP + MCP thật với ít nhất ba request / hai batch; ID và thứ tự đúng, production data qua FileService. Có staged edit → đọc lại overlay; disk không đổi và host còn review được sau success. Dùng disposable schema. |
| Quota/protocol | `cargo test --lib native_n4_limits` | Hết quota hoặc invalid terminal chặn dispatch/continuation; không replay/chạy trùng, không tăng bộ nhớ vô hạn. |
| Cancel/deadline/cleanup | `cargo test --lib native_n4_cancel -- --test-threads=1` | Cancel khi đang chờ HTTP/SSE, khi MCP operation đã bắt đầu và giữa batch; không chạy tool sau, không gửi thêm request, không commit; xác nhận cleanup theo mức thực sự chứng minh được. Dùng barrier/oneshot thay vì đoán bằng sleep. |

Chỉ chạy regression sát boundary nếu có thay đổi dùng chung: `cargo test --lib native_failed_turn_drops_queued_mutation -- --test-threads=1` nếu đụng lifecycle/queue; `cargo test --lib native_http_mcp_continuation_preserves_provider_id -- --test-threads=1` nếu đổi continuation/bridge. Nếu sửa dispatcher chung, chọn **đúng case** bị ảnh hưởng trong `agent_mcp`; không chạy test ACP nếu không đụng đường chung với ACP.

Giữ incremental Cargo và cùng target directory. Không `cargo clean`, không tắt incremental, không chạy hai filter chồng nhau. Dùng serial khi fixture cần. Lúc bàn giao, chạy nhóm test N4 bằng `cargo test --lib native_n4_ -- --test-threads=1` **hoặc** dùng kết quả các lượt hẹp nếu đã chạy trên cùng source cuối; không lặp cả hai chỉ để lấy số liệu. Chạy `cargo fmt --all && cargo fmt --all --check`, `cargo check --all-targets` và `git diff --check` một lần lúc chốt Rust code; `cargo check` không chạy test. **Không chạy `cargo test --all-targets` hay full suite ở N4.** Chỉ sửa Markdown thì kiểm tra diff, không build/test Rust.

## 5. Bàn giao N5

N4 PASS local khi entry point runtime (không phải fixture tự điều phối) chứng minh hoàn thành multi-request turn, giữ đúng correlation/ordering/quotas, xử lý cancel/timeout/error, không replay hoặc implicit commit, và có evidence cleanup với phạm vi rõ ràng. Nếu cleanup một operation đang chạy chưa được xác nhận, ghi `PARTIAL`/`BLOCKED` cho gate đó và nêu phần còn thiếu; không suy từ HTTP cancel hoặc pre-dispatch cancel. Báo cáo ghi lệnh targeted, passed/failed/ignored, source snapshot và các gate chưa chạy. Không claim Claude Code parity, CLI native, live provider hay Remote CI.
