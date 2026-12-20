# Native Agent — Phase N1, Revision 1: Contract nội bộ cho native Anthropic

Nguồn: [Native Agent Plan](../../native-agent/plan.md) và [báo cáo N0](../phase-N0/revision-1-rp.md). N0 PASS trong phạm vi offline trên HEAD `303bdf1ff7fd5f18fccfe567e387b5e234fa5641` **cùng working tree đã ghi trong báo cáo**, không phải baseline của riêng commit. Đây là kế hoạch N1, chưa phải kết quả triển khai.

## 1. Mục tiêu và phạm vi

Thêm các type và interface nội bộ đủ để một fake provider mô phỏng turn, kiểm tra lifecycle và correlation mà không cần mạng hoặc credential. Thiết kế phục vụ Anthropic/Claude trước; không viết native OpenAI/Codex hay tạo abstraction dự đoán API thứ hai.

- **N1:** định danh backend nội bộ, session/turn/request, event, lỗi redacted, contract tool boundary và fake provider.
- **N2:** Anthropic Messages API, HTTP/SSE, secret/config, retry và ánh xạ wire format.
- **N3:** nối MCP production, chuyển catalog thành tool definitions, thực thi tool qua authorization/FileService.
- **N4:** vòng lặp orchestration thật, cancel/timeout và cleanup resources; N1 chỉ định nghĩa và kiểm tra state transitions ở mức contract.
- **N5:** public CLI routing. N1 không thêm giá trị vào CLI parser, không đổi dispatcher, `agent::execute`, adapter mapping hay cấu hình ACP. Không có fallback hai chiều.
- Không cài adapter, không chạy live, không thay acceptance ACP hay quyết định gỡ ACP.

## 2. Trình tự thực hiện

### 2.1. Chốt boundary và vị trí code

1. Đối chiếu baseline N0 và trạng thái Git hiện tại, kể cả source/test chưa track. Không revert thay đổi có sẵn. Dùng `code_search` → `code_read` với checksum; bật `include_related` khi lần theo module, caller hoặc test. Nạp skill ForgeRust và references cần thiết trước khi sửa code.
2. Thêm module nội bộ `src/modules/agent/` nếu chưa có module tương đương; chỉ thêm khai báo module cần thiết ngoài thư mục này. Bắt đầu nhỏ: `mod.rs`, `contract.rs` và tests kề module hoặc một test target tập trung nếu phù hợp. Không tạo nhiều file rỗng theo tên dự kiến của phase sau.
3. Giữ nguyên ACP paths. `src/cli/commands/agent.rs::execute` là admission/launch ACP hiện có, không dùng làm entrypoint của fixture native. `src/modules/mcp/agent_session.rs::run_bridge` là stdio proxy ACP, không tái sử dụng như native provider interface. Dùng lại **domain authorization/catalog và FileService** đã có khi nối MCP ở N3; không viết lại chúng ở N1.

### 2.2. Định nghĩa identity và state

- Thêm `NativeBackend` nội bộ với variant `Anthropic`. Không cho code chọn executable hoặc endpoint dựa trên giá trị backend này. Public name dự kiến `native-anthropic` sẽ được nối ở N5.
- Tách `SessionId`, `TurnId`, `RequestId` và `ToolCallId` bằng typed identity hoặc abstraction hiện có. Host cấp identity và gắn context đã authorize; payload model không được cấp, đổi hoặc override actor/project/profile. Các request provider nối tiếp sau tool result cùng turn nhưng có request riêng.
- Chỉ có một turn đang hoạt động mỗi session trong phạm vi N1. Chấp nhận event chỉ khi đúng session/turn/request đang hoạt động. Correlate tool result với pending call theo identity đủ phạm vi, chỉ nhận một lần; không dùng riêng ID do provider trả về làm quyền gọi tool.
- Định nghĩa trạng thái `active`, `waiting_for_tools` và terminal (`completed`, `failed`, `cancelled`, `timed_out`). `tool_use` là điểm chờ, không phải hoàn thành. Chỉ `end_turn` trên request hợp lệ, không còn pending call, mới cho phép completion thành công. EOF hoặc stop reason chưa hỗ trợ không được thành success. Terminal không đổi bởi event đến muộn hoặc lặp lại; cancellation lặp là no-op.

### 2.3. Định nghĩa event, lỗi và giới hạn

- Phân biệt event từ provider (`TextDelta`, `ToolCall`, stop/failure) với thao tác host (`ToolResult`, cancel). `ToolCall` mang arguments đã hoàn chỉnh và bounded; không chạy tool từ JSON fragment. Không đưa wire DTO Anthropic vào type dùng chung.
- Định nghĩa mã lỗi hữu hạn cho config/credential, protocol/correlation, giới hạn, tool/permission, provider/transport, timeout và cancel. Chỉ xuất mã và message an toàn; không dùng raw provider error, payload, prompt, secret hoặc endpoint trong `Debug`/`Display` hay log.
- Định nghĩa giới hạn có đơn vị rõ (byte/event, byte/payload, số pending calls, tổng event hoặc budget per turn). Type/validator kiểm tra trước khi giữ thêm payload vào state; đánh dấu HTTP/SSE pre-allocation limits là trách nhiệm N2. Giá trị mặc định phải có test ở biên, không coi giới hạn per-frame là đủ cho cả turn.

### 2.4. Contract cho provider và tool boundary

- Định nghĩa provider interface nhỏ: nhận request nội bộ có context/correlation và trả luồng event bounded, hỗ trợ truyền cancellation signal. Fake provider tạo chuỗi event scripted, không mở socket, đọc secret, spawn process hoặc cần sleep để đồng bộ test. Không tích hợp transport thật trong N1.
- Tool context do host cung cấp. `direct_text_only` không có tool/project access; integrated profile chỉ có catalog từ `forgerust` và phải có context đã bind. Thiếu binding/readiness/catalog hợp lệ thì fail closed; không chuyển sang text-only để tiếp tục. Contract không cho prompt/model truyền server, token, project hoặc transaction override. `edit_commit` không nằm trong quyền của model. Không expose production dispatch từ fake fixture.
- Ghi rõ thứ tự gọi trong fixture: text delta → tool call hoàn chỉnh → host result đúng ID → request tiếp theo → `end_turn`; fixture này chỉ chứng minh contract, không chứng minh MCP production hay Anthropic API.

## 3. Kiểm thử và validation

Targeted tests: đường thành công có delta trước completion và tool result đúng ID; thiếu binding/readiness; sai session/turn/request; ID trùng hoặc result lặp; tool call chưa hoàn chỉnh hoặc quá giới hạn; stop khi còn pending; EOF không completion; cancel/timeout và event muộn; dữ liệu sentinel không xuất hiện trong diagnostics. Tách PASS của fake provider khỏi bất kỳ claim nào về transport, MCP live hay process cleanup.

Trên source cuối, chạy tuần tự theo prerequisite của repo, dùng schema test disposable nếu cần:

```bash
cargo fmt --all && cargo fmt --all --check
git diff --check
CARGO_INCREMENTAL=0 cargo check --all-targets
# Chạy targeted test theo tên module hoặc test target N1 thực tế.
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
for suite in agent_acp agent_mcp agent_runner_live agent_claude_contract file_read; do
  CARGO_INCREMENTAL=0 cargo test --test "$suite" -- --test-threads=1 || exit 1
done
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Sau sửa dùng lại `code_search` → `code_read` để xác nhận module/symbol/test và checksum khi index đã cập nhật. So sánh diff và checksum boundary ACP với N0; nếu baseline đã thay đổi từ trước N1 thì ghi rõ khác biệt, không ghi đè. Nếu formatter chạm file ACP ngoài phạm vi, không coi đó là thay đổi N1 được phép. Không chạy ignored/live tests, commit/push hoặc Remote CI nếu chưa được phép; ghi `NOT RUN`/`BLOCKED` và lý do tương ứng.

## 4. Điều kiện bàn giao N2

- Contract và fake tests đạt; tests chứng minh correlation, terminal state, bounds và redaction.
- ACP Codex/Claude giữ nguyên đường chạy, hành vi, tests và trạng thái acceptance. Không đưa native credential vào subprocess ACP.
- Báo cáo N1 ghi working-tree baseline/HEAD, files đổi, lệnh và kết quả pass/fail/ignored; không mượn CI SHA cũ hoặc test fixture làm bằng chứng live.
- N2 nhận contract đã kiểm thử để triển khai transport Anthropic. Public CLI vẫn chưa mở; MCP execution thật và cleanup lifecycle đầy đủ vẫn thuộc N3–N4.
