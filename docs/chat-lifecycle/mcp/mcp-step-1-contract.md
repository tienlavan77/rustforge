# Bước 1 — Đối chiếu production path và chốt contract tích hợp MCP

Ngày khảo sát: 2026-12-17.

Trạng thái: hoàn tất khảo sát bước 1; baseline thiết kế đã sửa theo thống nhất một terminal/một session chat tích hợp MCP. Chưa triển khai runtime chat-MCP; không phải bằng chứng nghiệm thu N6.

## Nguyên tắc hiệu chỉnh

Giữ ChatSessionService và transport chat làm đường chính. Mở rộng bằng catalog và vòng text/tool-call/tool-result trong cùng lượt, cùng session, cùng lịch sử. Không tạo đường “chat thường” và “làm việc” độc lập mà người dùng phải chọn. Native invoke chỉ là nguồn tái sử dụng từng thành phần đã kiểm chứng, không phải backend thay thế toàn bộ chat.

Lượt chỉ text vẫn hoạt động bình thường; lượt cần tool được dispatch theo quyền server. Capability/plan/approval là state nội bộ, không là work mode. Không mang timeout 120 giây, staging=true hay output channel nghẽn từ invoke sang. N6 là bộ kiểm chứng cho luồng tích hợp, không là runtime bắt buộc cho mọi message.

## 1. Phạm vi và bằng chứng khảo sát

Đã đọc source qua FileService, dùng code_search/code_read cho các symbol được index. Một số method impl không được code_read resolve nên dùng file_read theo phạm vi cụ thể.

Các điểm đã đối chiếu:

| Source / symbol | Hành vi hiện tại |
| --- | --- |
| `src/cli/commands/chat_session.rs::execute` | Lấy token, resolve project, mở session; POST message rồi chờ JSON ChatTurn. Ctrl+C ngừng chờ ở client, chưa có action cancel invocation. |
| `src/modules/chat_sessions/handler.rs::routes/message` | API Admin qua authenticate_with_app_state + require_role; owner lấy từ principal, project từ query. |
| `src/modules/chat_sessions/service.rs::message` | Lock session bằng GET_LOCK; lookup owner/project/session; kiểm tra active; idempotency request_id; đọc profile DB; lưu pending JSONL; gọi ChatTransport rồi lưu completed/failed. |
| `src/modules/chat_sessions/repository.rs` | SQL luôn scope owner/project; metadata hiện có profile_id nhưng không có profile_version, invocation hoặc plan. |
| `src/modules/agent_profiles/chat_transport.rs::ChatTransport` | Chat text Anthropic Messages hoặc OpenAI Responses, không catalog/tool loop; OpenAI dùng stream=false. |
| `src/modules/agent_profiles/invoke.rs::InvokeRuntime::invoke/execute` | Luồng native riêng: snapshot profile, active project, kiểm tra binding; semaphore 4, JoinSet giữ task; NativeBridge staged=true, lifetime 120 giây; response JSON đồng bộ. |
| `src/modules/agent_profiles/gateway.rs::profile_transport` | Native invoke hiện chỉ nhận profile anthropic. |
| `src/modules/agent/bridge.rs::NativeBridge` | Authorize Admin, tạo connection, schema registry, host correlation/tickets, dispatch và revoke/close; chưa bind chat_session_id hoặc profile version. |
| `src/modules/agent/orchestrator.rs::TurnRunner` | Anthropic tool continuation, budget, cancellation, outcome và cleanup tách biệt. Input hiện là prompt, không phải toàn bộ lịch sử chat đang lưu. |
| `src/modules/mcp/agent_session.rs::BoundMcpSession` | Endpoint loopback riêng từng session, credential host, một connection; dùng production registry/Session. Read catalog có 4 tool, staged catalog có 11 tool. |
| `src/modules/mcp/agent_session/native.rs::NativeConnection` | Initialize/list/call JSON-RPC trên connection bound; operation receipts, revoke và cleanup. |
| `src/modules/mcp/server.rs::agent_profile_session/agent_reader_request` | Kiểm tra metadata/root project; lọc catalog theo visibility; chặn scope override; dùng shared handle_request/admit_tool và overlay. |
| `src/modules/mcp/http.rs::HttpMcpState` | HTTP MCP có session user/project và event registry. Chưa phải chat invocation manager hoặc stream text/plan/tool-progress của chat. |
| `src/modules/agent/observer.rs` | Observer metadata bounded cho evidence; không mang text delta, không thay trực tiếp UI event stream. |
| `src/app_state.rs` | ChatSessionService và AgentProfileService cùng pool control-plane nhưng runtime/lifecycle còn tách biệt. |

Đọc thêm N6 `revision-19.md` và `revision-19-rp.md`: readiness/consent đã có targeted evidence; N6 vẫn PARTIAL, chưa đủ live A/B/C-SSE/C-RPC. Không kế thừa readiness PASS thành live PASS.

## 2. Sơ đồ luồng thực tế

### Terminal chat hiện tại

```text
CLI execute
 → JWT + project context + session selection
 → POST /api/admin/chat/sessions/{id}/messages?project_id=...
 → JWT/Admin middleware
 → ChatSessionService::message
 → GET_LOCK + owner/project lookup + active guard
 → profile DB → ChatTransport::from_profile
 → pending JSONL qua FileService + SQL checksum
 → Anthropic chat_text hoặc OpenAI Responses text
 → completed/failed JSONL
 → JSON ChatTurn → terminal
```

Không có MCP giữa ChatSessionService và ChatTransport hiện tại.

### Native invoke hiện tại

```text
POST /api/admin/agents/{id}/invoke
 → principal + InvokeRuntime
 → profile/project snapshot + binding validation
 → owned task (JoinSet / semaphore)
 → Anthropic profile transport
 → NativeBridge::create(staged=true)
 → TurnRunner::integrated
 → NativeConnection → BoundMcpSession loopback
 → agent_reader_request → admit_tool / handle_request
 → registry tools → FileService / search / overlay
 → correlated tool_result → provider continuation
 → runner close → JSON InvokeResponse
```

Native runtime đã chạy bên trong server; không cần terminal spawn standalone mcp-server. Hiện connector vẫn dùng loopback riêng bên trong server, không phải MCP HTTP public.

### Kiến trúc đích

```text
CLI / Browser / API
 → authenticated chat command API
 → ChatSessionService (giữ một session/lịch sử)
 → immutable SessionBinding + profile snapshot
 → mở rộng ChatTransport (Anthropic / OpenAI)
 ↔ text / tool_call / tool_result trong cùng lượt
 → scoped MCP dispatcher adapter
 → production registry + dispatcher
 → FileService / index / isolated overlay
 → persisted invocation state + authorized event stream
 → client render
```

Tái sử dụng registry/dispatcher/FileService/correlation/receipt và cleanup có chọn lọc. Chốt adapter nhỏ sau parity test; không bắt chat dùng nguyên NativeBridge/InvokeRuntime hoặc connector loopback. Giữ state session MCP theo lượt/session chat, không tạo tool engine song song, không gọi public MCP HTTP bằng JWT của người dùng.

## 3. Phần tái sử dụng và khoảng trống

### Tái sử dụng

- Auth middleware, owner/project lookup và FileService root confinement.
- Session ID 12 hex, JSONL/checksum/recovery, request_id idempotency.
- Profile repository, provider selection, gateway validation và secret loading.
- Production ToolRegistry/Session/admit_tool/handle_request.
- NativeBridge correlation, tickets, NativeConnection receipts và revoke-before-drain.
- Nguyên tắc budget/outcome/cleanup và evidence observer từ TurnRunner; không thay transport chat bằng nguyên runner Anthropic cũ.
- HostEditControl cho host-controlled overlay; không cấp commit cho model.
- Pattern owned tasks / draining của InvokeRuntime khi cần streaming/cancel; không tái sử dụng nguyên execute hoặc staging mặc định.

### Chưa thể nối thẳng

1. Native invoke không có chat session binding; invocation UUID hiện tạo ở response sau khi chạy, chưa là identity cấp trước admission.
2. Chat giữ lock DB connection qua toàn bộ provider await; async submit phải có reservation durable để nhả lock, tránh giữ khóa đến khi client đọc event.
3. Invoke mở staged=true mặc định; chat-MCP cấp file_read trước, rồi mới thêm search/read. Quyền read-only là policy nội bộ, không yêu cầu chọn mode.
4. Read catalog hiện gồm code_grep; kế hoạch đầu chỉ cấp file_read/code_search/code_read. Cần policy subset rõ ràng, không yêu cầu bật đủ catalog native cũ hoặc sửa catalog ACP toàn cục.
5. Bridge recheck Admin trước tool nhưng chưa recheck đầy đủ active project/profile version/chat owner mỗi tool dispatch.
6. Chat profile được load lại mỗi lượt; chưa pin version session.
7. TurnRunner gắn MessagesRequest/ContentBlock Anthropic; không có OpenAI Responses tool loop. OpenAI chat text PASS không chứng minh tool parity.
8. Native invoke tạo channel output dung lượng 32 rồi await runner.run trước khi recv. Có nguy cơ backpressure khi hơn 32 chunk; phải consume đồng thời, không tăng channel vô hạn.
9. Chat text không timeout chủ động; native TurnBudget mặc định 120 giây, MCP session tối đa 600 giây, RPC 30 giây. Không bê nguyên deadline native sang chat thường. Deadline công việc/N6 cần policy riêng và hiển thị rõ.
10. Invoke dùng Cancellation::default, chưa có API cancel handle gắn invocation; receiver HTTP bị drop không đồng nghĩa đã revoke tool/provider.
11. History hiện chỉ user/assistant text. Cần typed tool messages trong một lượt và checkpoint/reconciliation; không nhét JSON tool result thành text giả của user.
12. JSONL schema strict deny_unknown_fields; không thêm trường rồi cho decoder cũ đọc ngầm. Cần version/migration compatibility.
13. MCP HTTP event hiện có không thay thế chat events. Event observer metadata không chứa nội dung delta để render.
14. Profile lookup phục vụ tên agent ở CLI là metadata hiển thị, không dùng làm authority lựa chọn model/gateway.

## 4. Quyết định contract cho các bước sau

Đây là baseline thiết kế để triển khai; các DTO/route mới dưới đây chưa tồn tại.

### 4.1 Binding và profile version

- Identity server-side: actor_id từ JWT; chat_session_id, project_id, profile_id từ row owner-scoped.
- Thêm profile_version vào session bằng migration mới, không sửa migration đã áp dụng.
- Lúc admission nạp profile hiện tại: enabled và version phải khớp session.
- Nếu admin đổi profile giữa phiên: trả PROFILE_CHANGED, chưa gửi provider hoặc dispatch tool; người dùng tạo phiên mới để nhận cấu hình mới. Không tự chuyển gateway/model.
- Snapshot credential chỉ trong runtime memory; không copy key vào session, plan hoặc event.
- Với session cũ chưa có version: đánh dấu cần xác nhận binding hiện hành một lần trước lần gọi có MCP; không tự đoán version lịch sử.
- Mỗi dispatch recheck owner/actor quyền còn hiệu lực, active project, enabled profile, version và admission chưa revoke.
- Profile thay đổi khi provider request đang chạy: không thể thu hồi dữ liệu đã gửi; revoke admission/tool kế tiếp, ghi trạng thái và cleanup thực tế.

### 4.2 Capability trong một luồng chat

- Không có mode chat/work mà người dùng phải chuyển.
- Cùng ChatTransport nhận lịch sử và catalog được server cấp, trả text hoặc typed tool calls.
- Text → lưu/hiển thị câu trả lời; tool call → validate/dispatch → tool result → continuation đến khi kết thúc lượt.
- Rollout catalog: file_read trước; thêm code_search/code_read sau test; staged_edit sau approval; commit là action host riêng.
- Plan được soạn trong hội thoại; tool đọc chỉ chạy khi có capability, mutation phải có approval. Yêu cầu “chỉ lập kế hoạch/không tool” được tôn trọng.
- Model không được truyền mode, project, profile, gateway, token hoặc approval để nâng quyền.
- Provider chưa hỗ trợ tools vẫn chat text bình thường; khi phát sinh tool call không hỗ trợ phải báo lỗi capability rõ ràng. Không chuyển ngầm provider hoặc gọi invoke cũ.
- Tool domain error trả đúng call ID cho agent xử lý; protocol/transport error lưu failed và cleanup thực tế. Không tự retry hay fallback sang runtime cũ.

### 4.3 API commands v1

Giữ API messages làm đầu vào chung cho cả text và tool continuation. Giữ JSON ChatTurn tương thích client cũ; khi thêm async/SSE dùng version/negotiation rõ ràng. Các route invocations dưới đây chỉ quản lý lượt trong cùng chat session, không là route submit work riêng:

| Action đề xuất | Input client |
| --- | --- |
| POST /api/admin/chat/sessions/{sid}/messages?project_id=... (version async khi triển khai) | request_id (12 hex), content, optional expected_profile_version ở DTO version mới |
| GET /api/admin/chat/sessions/{sid}/invocations/{iid}?project_id=... | Không body |
| GET /api/admin/chat/sessions/{sid}/invocations/{iid}/events?project_id=... | Last-Event-ID/cursor |
| GET /api/admin/chat/sessions/{sid}/invocations/{iid}/tools/{call_id}?project_id=... | Chi tiết redacted, byte/page cursor bounded; chưa có endpoint hiện tại |
| POST /api/admin/chat/sessions/{sid}/invocations/{iid}/cancel?project_id=... | request_id |
| POST /api/admin/chat/sessions/{sid}/plans/{pid}/actions?project_id=... | action, expected_version, fingerprint, request_id; revision text khi edit |

- Client cũ nhận ChatTurn như hiện tại; client async opt-in mới nhận 202: api_version=1, session_id, invocation_id, status=queued, event_cursor. Không đổi semantics endpoint hiện có đột ngột.
- Body deny_unknown_fields, không nhận actor/project/profile/gateway/model override.
- Query project là scope assertion; chỉ row session xác thực mới là authority.
- invocation_id/plan_id dùng 12 hex theo quy ước người dùng. Native UUID correlation vẫn giữ opaque bên trong, có mapping host; không đổi native protocol cũ.
- Idempotency theo owner/project/session/request_id, cùng payload trả cùng invocation, payload khác trả conflict; không dùng retry tạo provider call mới.
- Một invocation active trên mỗi chat session, enforced xuyên server instance bằng database reservation/version guard; semaphore local chỉ giới hạn tài nguyên.
- Action plan chỉ bật khi bước 5/6 triển khai, không thêm endpoint giả chạy được.

### 4.4 Invocation state và persistence

State: queued → running → completed/failed hoặc cancelling → cancelled/unconfirmed. Outcome và cleanup_status lưu riêng; failed không tự có nghĩa cleanup closed.

Database chỉ lưu metadata: binding IDs/version, request ID, trạng thái, lease/owner, checkpoint cursor, checksum/path, error code và correlation mapping cần thiết. Nội dung trao đổi/tool/plan lưu JSON/JSONL qua FileService trong project, không SQL content.

Chat transcript giữ một lượt cho một yêu cầu của user; tool continuation không tạo user turn giả. Tách event journal versioned khỏi transcript hiện có; giới hạn file/event/result và retention. Tool result có thể chứa source code: chỉ principal đúng scope mới xem, redacted diagnostic/audit không chứa raw source, prompt hay secret.

Restart: reservation chưa hoàn tất phải reconcile thành interrupted/unconfirmed nếu chưa có receipt; không tự replay provider/tool. Không mất lịch sử hoặc ghi completed nếu cleanup chưa chứng minh.

### Lưu tool call/result theo session

Cấu trúc dự kiến, mọi thao tác qua FileService:

```text
.forgerust/messages/
  session-<session_id>.jsonl
  session-<session_id>/
    timeline.jsonl
    tools-<invocation_id>.jsonl
    events-<invocation_id>.jsonl
    results/
      result-<tool_call_id>.json
```

- File session giữ câu hỏi/câu trả lời; tools journal giữ các call/result theo thứ tự; events journal phục vụ hiển thị và reconnect. Không tạo session hay user turn mới cho mỗi tool.
- Record versioned chứa session_id, invocation_id, turn sequence, tool_call_id, tool name, arguments đã lọc secret, timestamp, trạng thái, kết quả/lỗi an toàn, checksum/index version/range khi tool cung cấp.
- Provider call ID được giữ trong mapping nội bộ riêng có scope; không coi nhãn do provider trả là quyền dispatch.
- Kết quả nhỏ lưu inline; kết quả lớn lưu file results riêng và tham chiếu path sinh bởi server, checksum, số byte và thông tin truncated. Giới hạn cụ thể từng tool/result/session phải được cấu hình và kiểm thử trước triển khai.
- Database chỉ chứa metadata/path/checksum/cursor/status, không chứa toàn bộ arguments, source, kết quả tool hoặc transcript.
- Persist call admission trước dispatch; persist result sau khi đã quan sát completion và trước continuation. Không ghi success từ việc chỉ enqueue hoặc từ lời agent.
- Crash giữa dispatch và ghi result phải đánh dấu interrupted/unconfirmed và reconcile bằng receipt; journal không bảo đảm exactly-once cho side effect ngoài transaction và không cho phép tự replay mutation.
- Không lưu JWT, API key, secret_ref, auth header hoặc giá trị secret trong arguments/result/log. Redaction phải theo schema/policy, không dựa duy nhất vào tên key.
- Journal/result có thể chứa source code riêng tư: áp dụng quyền và project boundary như transcript; không public static path, không tự đưa vào index/context. Binary/secret file bị loại theo policy.
- Khi xóa session, xóa cả transcript và journal/result được tham chiếu qua FileService, kiểm tra checksum/scope. Retention không xóa dữ liệu đang được invocation/overlay cần sử dụng.
- Lượt đang chạy gửi đúng tool result cần thiết về provider theo call ID; mở lại session chọn lịch sử trong budget context. Không gửi vô hạn toàn bộ journal, không đưa orphan result vào history, không dùng snapshot cũ làm bằng chứng file hiện tại.
- Kết quả lớn phải được chặn/truncate có dấu rõ ở boundary trước khi gửi provider. File reference không thay thế nội dung tool result nếu provider không có quyền truy cập file đó.

### Hiển thị tool ngay trong chat

Ví dụ UI mặc định:

```text
> Đọc README.md và tóm tắt.

Đang gọi file_read
  README.md · dòng 1–80
✓ Đã đọc 80 dòng

Tên agent> Nội dung tóm tắt...
```

- CLI/browser dùng chung event server: tool.started và tool.finished, kèm tool_call_id, sequence và trạng thái.
- Hiển thị tên tool, tóm tắt arguments an toàn (path/range/query bounded), running/success/error/cancelled/unconfirmed và kết quả tóm tắt. Path/range thực lấy từ tool; không bịa số dòng khi chưa có result.
- Không đổ toàn bộ source/raw JSON vào khung chat. Thêm thao tác xem chi tiết bằng tool_call_id qua API owner/project/session-scoped; CLI/browser có adapter hiển thị riêng.
- API chi tiết phải giới hạn byte/trang, trả checksum/truncation và kiểm tra quyền lại. Arguments/result đã redacted, không lộ raw provider payload hoặc credential.
- Chỉ hiện dấu thành công khi result xác nhận hoàn tất; mutation overlay ghi “đã stage”, không ghi “đã lưu disk”.
- Dedupe theo event_id/tool_call_id, giữ thứ tự và khôi phục khi reconnect; không tạo thêm tool execution.
- Escape ký tự điều khiển/ANSI và render browser dạng text an toàn; tool output không được điều khiển terminal hoặc chèn HTML.

### Canonical timeline và thứ tự toàn session

Đây là contract bổ sung thay thế mọi quy định cũ chỉ sắp thứ tự trong invocation.

- File canonical: `.forgerust/messages/session-<session_id>/timeline.jsonl`, ghi user.message, assistant.text, tool.call/result, trạng thái plan/approval và invocation/cleanup.
- Mỗi record có schema_version, event_id, session_sequence, turn_sequence, invocation_id (khi có), tool_call_id (khi có), type, timestamp và payload/reference.
- session_sequence tăng nghiêm ngặt xuyên toàn session dưới lock/reservation server; timestamp và provider call ID không dùng làm thứ tự. turn_sequence giữ nghĩa lượt ChatTurn hiện tại.
- tools/events journal là dữ liệu chi tiết/projection có references về canonical record; không tạo sequence cạnh tranh. Nội dung trùng giữa transcript và timeline không được render hai lần.
- Assistant text phải giữ vị trí trước/sau tool; không gom toàn bộ response cuối xuống dưới làm mất thứ tự gốc. Delta có thể coalesce thành segment liền kề nhưng không qua ranh giới tool/event.
- Durable append + SQL checkpoint/intent/checksum phải recover crash; persist event trước publish. Không dùng allocation trong memory làm bằng chứng event đã lưu.
- GET history bổ sung versioned timeline pagination theo session_sequence; client đọc đủ các trang hoặc cuộn tải tiếp để xem toàn bộ lịch sử. Giữ API ChatTurn cũ tương thích.
- SSE cursor là session_sequence, dùng cùng thứ tự history; event_id duy nhất dùng dedupe. Event journal per invocation chỉ là projection, không source authority thứ hai.
- Restore chỉ đọc file/checkpoint: không gọi provider, không dispatch tool, không tự resume mutation. Invocation đang chạy có thể subscribe; invocation mất owner/receipt hiển thị interrupted/unconfirmed.
- Lịch sử cũ chuyển thành projection canonical xác định/idempotent từ các lượt đã lưu; không tự sinh tool call/result trước đây không có.
- Nội dung lịch sử còn tồn tại đến khi user xóa session. Retention chỉ trim stream buffer/projection tái tạo được; không âm thầm xóa canonical text/tool history. Thiếu/corrupt file reference phải báo trạng thái không đầy đủ.
- Mở lại phải thấy nội dung chat và đúng thứ tự tool như trước khi quit, mặc định tool summary và xem được detail; context gửi provider vẫn chọn riêng theo budget.

### 4.5 Event envelope v1

Mọi event có: schema_version, event_id, session_sequence, turn_sequence, session_id, invocation_id (nếu có), tool_call_id (nếu có), type, timestamp, payload/reference typed. Không dùng sequence cục bộ invocation để sắp lịch sử session.

Event: invocation.queued/started, text.delta, tool.started/finished, plan.proposed/updated, approval.required, invocation.failed/cancelled/completed, cleanup.closed/unconfirmed.

- tool_call_id do host cấp; provider_call_id chỉ mapping nội bộ. Result phải map đúng tool call và invocation.
- Không xuất JWT, API key, secret_ref, provider header hoặc raw upstream error.
- SSE ID/cursor dùng session_sequence tăng xuyên toàn session; replay chỉ hiển thị canonical timeline đã lưu, không replay execution.
- Cursor đã bị retention loại bỏ: trả lỗi event_cursor_expired kèm trạng thái để client GET snapshot; không giả định gap là complete.
- Buffer bounded: subscriber chậm phải reconnect/snapshot, không block runtime cleanup.
- Mỗi request stream/status/cancel đều xác thực owner/project/session. Không mở public event link có token trong URL.
- Browser dùng Authorization header qua fetch streaming; không yêu cầu browser giữ provider key.

### 4.6 Cancellation và deadlines

- ::quit đóng client và giữ login/chat history; không đồng nghĩa cancel.
- Ctrl+C khi đang chạy gửi cancel action đúng invocation rồi chờ receipt trong giới hạn cleanup.
- Browser Stop dùng cùng action; disconnect chỉ ngừng subscribe, không mặc định abort việc của client khác.
- Cancel idempotent; revoke trước drain, chặn tool mới; báo unconfirmed nếu RPC/domain I/O chưa chứng minh dừng.
- Server shutdown đóng admission rồi drain owned tasks, giữ trạng thái recovery.
- Không thêm timeout gateway cho chat text. Tool/runtime lease và N6 caps cấu hình riêng, hiển thị cho user; lease hết hạn phải revoke/cleanup, không âm thầm tạo session mới hoặc retry.

## 5. File và validation theo thứ tự triển khai mới

Số bước bên dưới theo mcp-todo-list.md đã cập nhật; khảo sát ban đầu là đầu vào, không phải implementation PASS.

| Bước | File/module dự kiến | Validation cần có |
| --- | --- | --- |
| 1 — Binding/schema | chat_sessions/model.rs, repository.rs, service.rs; migration mới | owner/project/profile version, duplicate submit, concurrent sequence, tương thích migration |
| 2 — Timeline/restore | chat_sessions/timeline.rs mới, message_store.rs, FileService journal helper, history handler, CLI history renderer | roundtrip đầy đủ, quit/open/restart, legacy projection, orphan/corrupt reference, zero execution khi restore |
| 3 — file_read continuation | agent_profiles/chat_transport.rs, adapter provider; scoped MCP adapter, bridge/dispatcher guards | Anthropic/OpenAI wire contract, text/tool/text, hơn 32 chunk, revoked rights, no invoke fallback, cleanup |
| 4 — Live progress/SSE | chat_sessions/event.rs, handler.rs, runtime ownership trong app_state/shutdown, CLI renderer | history/live parity, global session cursor, slow subscriber, dedupe, detail auth, escape ANSI/HTML |
| 5 — Search/read | catalog policy, code_search/code_read boundary, chat tool adapter | project/index/checksum/range, stale result, result/context limits, reopen ordering |
| 6 — Plan/approval | chat_sessions/plan.rs mới, DTO/repository/handler, migration mới | revision fingerprint, stale approval, stop, active/enabled, restore |
| 7 — Overlay/commit | mcp/agent_edits.rs, tools/edit_overlay.rs, FileService workspace transaction | stage/readback/discard, diff approval, checksum, isolated workspace, no agent commit |
| 8 — Cancel/cleanup | runtime/cancellation, mcp/native_operation.rs, shutdown/event | revoke-before-drain, SSE/RPC độc lập, restart reconciliation, uncertain receipt |
| 9 — Test/N6 | bounded execution backend, tests/chat_sessions_api.rs, CLI/PTY, native evidence fixtures | approved command, offline production integration rồi live A/B/C-SSE/C-RPC riêng |

Mọi bước: giữ regression chat nhiều lượt và mở lại session; không đổi provider/profile/history ngầm. Chỉ chạy test liên quan code đã sửa, không full regression mặc định.

Tool persistence phải kiểm thử inline/external-result, redaction, truncated/context budget, crash trước/sau result, không replay mutation, cross-project detail denial và xóa session kèm journal/result.

## 6. Gate nghiệm thu timeline trước tool

Trước khi bật file_read production phải chứng minh bằng test:

1. Lưu user message → assistant text trước tool → tool call → result → assistant text sau tool → lượt tiếp theo theo session_sequence duy nhất.
2. Quit/open và restart đọc lại cùng nội dung/thứ tự; mở được detail result, không render trùng transcript/projection.
3. Chỉ restore tạo 0 provider request và 0 tool execution.
4. Lịch sử nhiều trang vẫn truy cập đầy đủ; context gửi provider có giới hạn độc lập.
5. Interrupted/unconfirmed được giữ đúng, không tự replay hoặc biến thành completed.
6. Dữ liệu cũ chuyển projection idempotent, không bịa tool history.
7. Secret bị loại; file/reference/checksum lỗi được báo rõ; xóa session đúng scope và đầy đủ.

Chuỗi tool trong test bước 2 là event tổng hợp để kiểm tra lưu/khôi phục; chưa được gọi là MCP integration hoặc N6 live evidence.

## 7. Trạng thái và bước tiếp theo

- Khảo sát production path: đã thực hiện ngày 2026-12-17.
- Kế hoạch/contract: đã cập nhật theo một luồng chat và yêu cầu restore đầy đủ text/tool ordering.
- Bước 1 triển khai mới (binding/schema): chưa nghiệm thu.
- Bước 2 timeline/restore và các bước MCP tiếp theo: chưa nghiệm thu.
- N6: vẫn PARTIAL, cần evidence độc lập theo gate hiện hành.

Lượt cập nhật này chỉ đọc/ghi tài liệu qua FileService; không sửa runtime, chạy provider, migration, build, install CLI hoặc commit/push. Không ghi nhận test PASS mới.

Bắt đầu code ở bước 1 binding/schema, sau đó bước 2 timeline; giữ ChatSessionService/ChatTransport làm luồng chính, không thay bằng InvokeRuntime. Các thay đổi contract sau này phải cập nhật kế hoạch và test tương ứng.
