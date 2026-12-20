# MCP trong terminal chat — todo cho nghiệm thu N6

## Phạm vi

Tích hợp MCP vào terminal chat theo từng lớp kiểm soát để tiến tới nghiệm thu Phase N6. Không mở toàn bộ tool mutation ngay từ đầu.

N6 hiện đã có smoke kết nối provider, nhưng các ca A/B/C vẫn chưa có trusted live evidence đầy đủ.

## Nguyên tắc tích hợp đã thống nhất

Một terminal, một chat session và một lịch sử hội thoại liên tục để vừa chat vừa làm việc code như Codex CLI. Không có yêu cầu chuyển sang “work mode”, mở session khác hoặc gọi route native invoke riêng để dùng tool.

Mở rộng luồng chat ổn định hiện tại: gửi lịch sử và catalog được cấp → provider trả text hoặc tool call → server validate/dispatch MCP → trả tool result theo đúng giao thức → provider tiếp tục trả lời trong cùng lượt. Lượt chỉ text kết thúc như hiện tại, không bị coi là lỗi vì không dùng tool.

Tích hợp tăng dần: file_read → code_search/code_read → overlay chỉnh sửa → duyệt diff/commit → chạy test. Chỉ tái sử dụng có chọn lọc registry, dispatcher, FileService, correlation và cleanup từ native. Không thay ChatTransport bằng nguyên InvokeRuntime/TurnRunner cũ, không mang staging mặc định, timeout 120 giây hoặc cách đọc output channel sau khi runner kết thúc vào chat.

Các capability là quyền nội bộ server, không phải chế độ người dùng phải chọn. Plan/approval là trạng thái trong cuộc trò chuyện; phân loại intent không tự đổi đường gọi provider hoặc cấp quyền. N6 kiểm chứng luồng tích hợp, không áp toàn bộ acceptance harness lên mọi lượt chat.

## Kiến trúc dùng chung trên ForgeRust Server

```text
Terminal CLI ─┐
Browser UI   ─┼─> ForgeRust Server ─> agent runtime ─> shared MCP handler/tools
API client   ─┘                         ↕
                                  provider transport
```

- ForgeRust Server sở hữu runtime, MCP session logic, tool dispatch, plan, approval và audit.
- CLI/browser chỉ gửi message, hiển thị tiến độ/kế hoạch/diff và gửi thao tác người dùng qua API.
- Provider trả tool call; server kiểm tra scope rồi dispatch qua shared MCP handler và gửi tool result về đúng provider invocation.
- Tái sử dụng handler/registry/session MCP hiện có; không spawn MCP server riêng ở terminal. Connector loopback native chỉ được tái sử dụng nếu qua parity test và giữ đúng catalog/scope/lifecycle của chat; không mặc định bắt chat phụ thuộc connector này.
- `forgerust mcp-server --project-id ...` vẫn là adapter standalone cho client MCP bên ngoài, không phải runtime chat mới.
- Nhiều client cùng kết nối server vẫn phải cách ly actor/project/session/invocation. Không dùng MCP session singleton hoặc workspace overlay chung.
- Một chat session có thể có nhiều client kết nối, nhưng chỉ một lượt thực thi có quyền mutation tại một thời điểm. Client kết nối lại không tự tạo thêm invocation.
- Không expose MCP credential hoặc API key của provider cho browser. Không mở discovery toàn bộ tool chỉ vì client đăng nhập.
- Dùng HTTP cho command; bổ sung SSE cho event khi triển khai streaming. WebSocket không bắt buộc.
- Các state thay đổi phải nằm server-side để browser sau này dùng cùng flow, không phụ thuộc lệnh `::...` của terminal.

## 1. MCP session bound

- Gắn mỗi MCP session với `chat_session_id`, `project_id` và `profile_id`.
- Chỉ lấy project/profile từ session và database.
- Không nhận `project_id`, provider, gateway hoặc model từ message của agent.
- Kiểm tra project active và profile enabled trước mỗi request MCP.
- Từ chối cross-project và cross-profile access.
- Gắn correlation ID cho chat turn, MCP request và tool result.

## 2. Read-only tool catalog

Bật trước các tool không mutation:

- `file_read`
- `code_search`
- `code_read`

Yêu cầu:

- Catalog do ForgeRust cấp, không lấy tùy ý từ agent.
- File phải đọc qua FileService và giữ project root boundary.
- `code_search` phải chạy trên index đúng project.
- `code_read` phải kiểm tra checksum/index version.
- Không cho sửa file, chạy lệnh hoặc commit trong lớp này.

## 2a. Lưu và hiển thị tool call/result

- Giữ transcript hiện tại ở `.forgerust/messages/session-<session_id>.jsonl`.
- Lưu tool call/result trong `.forgerust/messages/session-<session_id>/tools-<invocation_id>.jsonl`.
- Timeline canonical lưu `timeline.jsonl` trong cùng thư mục session, dùng session_sequence xuyên mọi lượt; event reconnect `events-<invocation_id>.jsonl` chỉ là projection; kết quả lớn tham chiếu `results/result-<tool_call_id>.json` có checksum, byte count và trạng thái truncated.
- Lưu arguments/result đã lọc secret, tool/call IDs, thứ tự, trạng thái và checksum/index/range do tool cung cấp. Database chỉ giữ metadata và tham chiếu.
- Persist qua FileService; không ghi key/JWT/auth header; context provider chọn phần cần thiết trong budget, không gửi toàn bộ journal vô hạn.
- Hiển thị trong cùng chat: tên tool, path/range/query an toàn, trạng thái đang chạy/thành công/lỗi và tóm tắt kết quả. Kết quả đầy đủ xem qua thao tác chi tiết có authorization và giới hạn dung lượng.
- Dấu thành công phải dựa trên result thực; stage không đồng nghĩa commit disk. Reconnect chỉ khôi phục hiển thị, không chạy lại tool.
- Xóa session phải xử lý cả journal/result liên quan đúng scope/checksum.
- Xem contract chi tiết và layout trong [mcp-step-1-contract.md](mcp-step-1-contract.md), mục 4.4.

## 3. Kế hoạch trong cùng hội thoại

- Dấu hiệu work request giúp đề xuất kế hoạch trong chat session hiện tại, không chuyển sang runtime riêng.
- Agent có thể dùng tool chỉ đọc đã được cấp để khảo sát trước khi trình kế hoạch. Khi người dùng yêu cầu chỉ lập kế hoạch/không tool thì server tôn trọng phạm vi đó.
- Không gọi tool mutation hoặc thực thi lệnh khi chưa duyệt.
- Terminal hiển thị plan, plan ID và version.
- Chờ `::plan approve`, `::plan edit` hoặc `::plan stop`.
- Approval phải bind session, project, profile, plan ID, version và fingerprint.

## 4. Approval và overlay

Với project/profile có policy yêu cầu approval, sau approval mới mở:

- `edit_begin`
- `edit_file` hoặc `apply_patch`
- `edit_diff`

Approval là policy tùy chọn, không phải yêu cầu cứng cho mọi user hoặc mọi session. Server quyết định theo actor, project, profile và capability policy. User/profile có thể được cấp quyền mutation trực tiếp; khi đó server vẫn kiểm tra scope, checksum, audit và lifecycle nhưng không hỏi lại approval.

Ràng buộc:

- Mọi thay đổi nằm trong overlay trước khi commit.
- Hiển thị diff cho người dùng.
- Người dùng có thể discard.
- Agent không tự commit nếu policy project/profile không cấp quyền commit trực tiếp.
- Kiểm tra checksum trước và sau mỗi mutation.

## 5. Test execution

- Agent đề xuất lệnh test bounded.
- Người dùng duyệt từng lệnh.
- Thu output giới hạn kích thước và thời gian.
- Phân biệt `PASS`, `FAIL`, `TIMEOUT`, `NOT_RUN`.
- Không cho lệnh vượt project root hoặc gọi secret ngoài scope.
- Lưu correlation và evidence redacted.

## 6. N6 scenario acceptance

### Ca A — search/read/explain

- Tool/result correlation.
- Project binding.
- Symbol checksum và range.
- Semantic facts bounded.
- Không ghi raw transcript hoặc secret vào packet.

### Ca B — overlay

- Stage file.
- Readback từ overlay.
- Hiển thị diff.
- Discard/close overlay.
- Xác nhận file không còn trong overlay.
- Đọc disk qua FileService và so sánh snapshot.

### Ca C-SSE

- Nhận text delta thật.
- Signal hoặc client abort.
- Revoke trước drain.
- Receipt và cleanup đáng tin cậy.
- Nếu không chứng minh được thì giữ `UNCONFIRMED`.

### Ca C-RPC

- Invocation-specific admission.
- Revoke trước drain.
- Trusted termination receipt.
- Không suy bằng chứng RPC từ ca SSE.

## 7. Validation theo lớp

Sau mỗi lớp chạy targeted validation:

- MCP session/project isolation.
- Read-only tool catalog.
- Lập kế hoạch trong cùng session; chỉ gọi tool đọc được cấp, không mutation khi chưa duyệt. No-provider chỉ áp dụng preflight/consent boundary N6.
- Approval fingerprint/version guard.
- Overlay readback/discard.
- Bounded test execution.
- Cleanup và cancellation transitions.

Lệnh tối thiểu:

```bash
cargo fmt --all --check
cargo check --bin forgerust
git diff --check
```

Không chạy provider live, full suite, Remote CI, install CLI, commit hoặc push mặc định khi chưa có consent phù hợp.

## 8. Thứ tự triển khai mới

```text
1. Binding + schema timeline
→ 2. Lưu/khôi phục timeline đầy đủ
→ 3. file_read trong cùng luồng chat
→ 4. Hiển thị tiến độ và SSE dùng chung
→ 5. code_search + code_read
→ 6. Mở rộng read-only catalog còn thiếu (`code_grep`, skill discovery/load và các adapter đọc liên quan)
→ 7. Overlay + duyệt diff + commit
→ 8. Kế hoạch và approval trong hội thoại
→ 9. Cancel/reconnect/cleanup
→ 10. Chạy test có kiểm soát và nghiệm thu N6
```

Đây là thứ tự thay thế danh sách triển khai cũ. Khảo sát bước 1 đã hoàn tất là đầu vào thiết kế, không có nghĩa bước 1 triển khai mới đã hoàn tất. Các mục 1–7 phía trên mô tả phạm vi, không quyết định thứ tự code.

**Điều kiện bắt buộc:** lưu và khôi phục timeline phải đạt trước khi bật tool. Không triển khai tool trước rồi vá lịch sử sau. Chưa có bước triển khai nào dưới đây được đánh dấu PASS từ việc cập nhật tài liệu.

## 9. Kế hoạch thực hiện từng bước

### Bước 1 — Binding và schema timeline

- Kế thừa khảo sát [mcp-step-1-contract.md](mcp-step-1-contract.md); giữ ChatSessionService/ChatTransport làm luồng chính, không thay bằng InvokeRuntime.
- Bind actor xác thực, session, project, profile/version; kiểm tra active/enabled, xử lý session cũ cần xác nhận version.
- Dùng migration mới cho metadata timeline/invocation; không sửa migration đã áp dụng.
- Chốt session_sequence tăng xuyên mọi lượt; turn_sequence là số lượt chat hiện có, không đổi nghĩa.
- Chốt envelope schema_version, event_id, session_sequence, turn_sequence, invocation_id, tool_call_id, type và payload/reference.
- Thiết kế một canonical timeline cho nội dung đã lưu; tools/results là dữ liệu tham chiếu, không phải timeline độc lập cần sắp xếp theo timestamp.
- Cấp sequence và ghi file qua FileService dưới session lock; SQL chỉ giữ metadata/checksum/cursor và intent phục hồi.
- Nghiệm thu: schema tương thích lịch sử cũ, owner/project/profile isolation, nhiều writer không trùng sequence, idempotency và checksum.
- Đầu ra: contract/schema và storage primitives; chưa bật MCP tools.

### Bước 2 — Lưu và khôi phục timeline đầy đủ

Trạng thái: PLANNED. Kế hoạch code chi tiết và acceptance gate: [mcp-step-2-plan.md](mcp-step-2-plan.md). Chưa bật MCP tool.

- Ghi owner message, assistant text theo từng đoạn có vị trí trước/sau tool, tool call/result, lỗi và terminal status theo session_sequence.
- Dùng timeline journal canonical; tools journal/result file có reference/checksum, tránh copy hai bản nội dung assistant hoặc result rồi render trùng.
- Tương thích JSONL hội thoại cũ: tạo projection event xác định, idempotent, giữ nguyên nội dung/thứ tự lượt cũ; không suy ra tool history không tồn tại.
- Mở lại session đọc timeline phân trang đến đủ lịch sử, có thể tải lười khi cuộn. Không chỉ hiển thị trang cuối mà bỏ mất các lượt trước.
- Renderer ban đầu phục hồi text/tool summary đúng thứ tự; xem được chi tiết result đã lưu. Có thể dùng event tổng hợp ở test khi chưa bật tool production.
- ::quit giữ transcript, timeline, token và references. Mở lại không gọi provider, không dispatch tool, không tự replay mutation.
- Client quit giữa lượt: mở lại hiển thị snapshot đang chạy hoặc interrupted/unconfirmed theo trạng thái server; không tự ghi completed.
- Atomic persistence/recovery phân biệt call admitted, dispatched, result observed và result durable. File/checksum lỗi phải báo rõ, không bỏ qua event âm thầm.
- Nghiệm thu: quit/open nhiều lần, restart server, text → call → result → text → lượt tiếp theo, result lớn, missing/corrupt reference, duplicate request, concurrent append, xóa session đầy đủ.
- **Gate:** số provider/tool execution khi chỉ mở lại phải bằng 0; timeline trước/sau mở lại có cùng nội dung và thứ tự.

### Bước 3 — Tích hợp file_read trong luồng chat

Trạng thái: PLANNED. Kế hoạch code và acceptance gate: [mcp-step-3-plan.md](mcp-step-3-plan.md). Chỉ bật file_read; chưa bật các tool khác.

- Chỉ expose file_read trước; cùng terminal/session/history/profile, không có work mode riêng.
- Mở rộng transport Anthropic Messages và OpenAI Responses đúng wire schema, nhận text hoặc tool call; text-only vẫn hợp lệ.
- Tool call → admission scoped → shared MCP dispatcher → durable result → provider continuation trong cùng lượt.
- Dùng storage/timeline đã đạt bước 2 ngay từ call đầu; giữ host/provider call mapping đúng scope.
- Tool domain error trả đúng call ID; protocol/transport lỗi kết thúc lượt rõ ràng, không tự retry hoặc fallback invoke cũ.
- Consume output đồng thời; không mang timeout gateway 120 giây, staging mặc định hoặc channel nghẽn từ invoke.
- Nghiệm thu bằng provider fixture: chat → đọc file → giải thích → chat tiếp → quit/open đúng timeline; malformed call, scope override, revoked rights, output hơn 32 chunk và cleanup.
- Tối thiểu cancel/revoke/close phải có từ khi tool được bật; bước 9 hoàn thiện matrix, không trì hoãn an toàn đến bước 9.

### Bước 4 — Tiến độ trực tiếp và API/SSE dùng chung

- Live view và history renderer cùng đọc schema canonical đã có; không thêm history format thứ hai.
- API message dùng chung điều phối chat/tool; thêm async/SSE tương thích client cũ, invocation chỉ là metadata lượt.
- Event stream dùng session_sequence làm thứ tự/cursor; persist trước publish, dedupe khi reconnect và không chạy lại execution.
- Hiển thị tên tool, path/range/query an toàn, trạng thái và summary trong chat; có detail API bounded đúng owner/project/session.
- CLI/browser dùng chung API/event; không để terminal tự chạy MCP.
- Subscriber chậm có snapshot/reconnect; escape ANSI/HTML, không lộ secret và không block cleanup.
- Nghiệm thu: live/reopened timeline tương đương, hai client, cursor gap, duplicate event, slow subscriber và CLI PTY.

### Bước 5 — Thêm code_search và code_read

- Mở rộng catalog chỉ đọc sau khi file_read đạt.
- Search theo project, đọc symbol theo checksum/index và giữ stale/error đúng thực tế.
- Lưu query/call/result/version/range và hiển thị theo timeline chung.
- Context provider có budget; lịch sử hiển thị đầy đủ không đồng nghĩa gửi tất cả journal lên provider.
- Nghiệm thu: search → read → explain trong cùng lượt, stale checksum, cross-project denial, result lớn và quit/open đúng thứ tự.
- Chuẩn bị evidence ca A, chưa gọi fixture PASS là live N6 PASS.

### Bước 6 — Mở rộng read-only catalog để agent làm việc hiệu quả

Mục tiêu của bước này là bổ sung các tool đọc còn thiếu trước khi đầu tư vào UX plan/approval. Bước này không mở mutation và không cho agent tự sửa file.

- Thêm `code_grep` vào chat catalog với schema bounded giống MCP production; giữ project root, exclude, glob, multiline, context và giới hạn output.
- Thêm adapter chat cho `skills_discover`, `skills_load` và `skills_discover_and_load` nếu profile/session policy cho phép; scope global/project do server quyết định, không nhận root/loader từ agent.
- Giữ `file_read`, `code_search`, `code_read` và tool mới trong một trusted catalog snapshot; provider không được tự yêu cầu tool ngoài snapshot.
- Persist query, filter, skill ID/checksum/revision, result summary và tool correlation vào canonical timeline; không lưu credential, raw secret hoặc payload không bounded.
- `code_grep` chạy qua FileService/code-grep domain path; không tạo SQL hoặc filesystem adapter riêng cho chat.
- Skill load phải kiểm tra checksum/revision và scope; project skill không được đọc vượt project root, global skill chỉ trả nội dung đã ingest/authorized.
- Thêm CLI/API parity chỉ khi dùng cùng domain service; không dùng route invoke cũ để giả lập chat continuation.
- Nghiệm thu: grep/search/read/skill-load trong cùng session, result lớn bị bounded, stale checksum/revision fail closed, cross-project/root denial, quit/reopen không replay tool.
- Chạy targeted unit, integration disposable và chat continuation tests; live provider/full regression báo riêng.

### Bước 7 — Overlay, duyệt diff và commit

- Cấp staged edit theo policy server hiện hành: direct-authorized hoặc approval-required; không phụ thuộc UX plan/approval của Bước 8. Giữ workspace scoped và FileService/checksum guards.
- Hiển thị staged/diff/readback/discard trong cùng timeline. Stage không phải disk commit.
- Commit cần user duyệt diff riêng, bind checksum/workspace/version; model không tự commit.
- Nghiệm thu: disk không đổi khi stage/discard, stale diff bị chặn, cross-session overlay isolation, crash recovery và mở lại xem đúng trạng thái.
- Chuẩn bị ca B và giữ receipt/cleanup độc lập.

### Bước 8 — Kế hoạch và approval trong hội thoại

- Trước khi code, chạy agent khảo sát nền từ prompt/kế hoạch, tạo bộ ngữ cảnh có checksum và bằng chứng rồi bàn giao cho agent code chính trong cùng session. Agent khảo sát chỉ đọc; agent chính đối soát stale source và binding trước mutation. Thiết kế, lưu trữ và acceptance chi tiết: [work-or-chat.md](../work-or-chat.md#bổ-sung-bước-8--agent-khảo-sát-nền-trước-khi-code). Trạng thái: PLANNED.
- Intent chỉ hỗ trợ đề xuất kế hoạch, không đổi runtime hoặc tự cấp quyền; xét ngữ cảnh/phủ định.
- Agent có thể khảo sát bằng tool đọc đã cấp; tôn trọng yêu cầu chỉ lập kế hoạch/không tool.
- Plan show/edit/stop là state/action trong cùng session; chỉ dùng bước approve khi policy của actor/project/profile yêu cầu.
- Nếu approval được bật, bind owner/session/project/profile version/plan version và edit làm approval cũ stale.
- Nếu policy cấp quyền trực tiếp, ghi capability grant/audit tương ứng và không tạo prompt approval giả.
- Nghiệm thu cả hai policy: approval-required và direct-authorized; inactive/disabled/profile changed vẫn phải fail closed.

### Bước 9 — Hoàn thiện cancel, reconnect và cleanup

- Nâng test matrix cancel/revoke/receipt đã có từ bước 3; Ctrl+C/browser Stop dùng action scoped invocation.
- ::quit/disconnect chỉ đóng client, không tự cancel việc của client khác; không replay provider/tool khi reconnect.
- Revoke trước drain; kiểm chứng riêng SSE và RPC, ghi unconfirmed khi chưa có termination proof.
- Shutdown đóng admission rồi drain owned tasks; reconcile lease/reservation sau restart, không tự retry side effect.
- Nghiệm thu: duplicate cancel, client abort, two-client reconnect, revoked permission, RPC còn chạy và cleanup timeout.
- Chuẩn bị evidence C-SSE/C-RPC riêng biệt.

### Bước 10 — Chạy test có kiểm soát và nghiệm thu N6

- Thêm execution backend đúng cwd/project cho lệnh được duyệt, output/time bounds, exit/cancel/timeout rõ ràng; persist events trong cùng timeline.
- Chạy targeted validation của boundary vừa sửa trên fixture trong .forgerust/tmp và schema disposable; không database nghiệp vụ.
- Chạy offline production integration A/B/C-SSE/C-RPC qua chat-MCP, không route invoke cũ hoặc bypass guard.
- Live: đối chiếu N6 revision mới nhất; packet/provenance, protocol/model/gateway, caps, budget/quota và consent theo gate hiện hành.
- Từng attempt live độc lập, không tự retry. Thu request/cost/receipt/cleanup evidence; thiếu giữ PARTIAL/NOT VERIFIED/UNCONFIRMED.
- Nghiệm thu bắt buộc quit/open sau các ca: giữ nội dung/thứ tự text-tool, không có provider/tool request mới do restore.
- Báo cáo từng lớp và scenario, không gộp fixture/local thành live PASS. Browser triển khai UI riêng trên contract đã có.

## Acceptance cuối

Chỉ nâng N6 khỏi `PARTIAL` khi có evidence độc lập cho A/B/C-SSE/C-RPC, gồm request/correlation, tool result, overlay, cancellation, receipt, cleanup và project isolation. Không dùng smoke connectivity hoặc output của agent để thay thế evidence này.
