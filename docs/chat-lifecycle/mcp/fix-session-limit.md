# Kế hoạch triển khai — fix giới hạn chat session

Ngày: 2026-12-18 · Trạng thái: `PLANNED` — chưa triển khai.

## 1. Lỗi cần sửa và quyết định đã chốt

`ChatSessionService::message` dựng toàn bộ cặp user/assistant từ các lượt `completed`, nối message mới rồi gọi `ChatRequest::validate`. Với 51 exchange hoàn chỉnh, `hello` tạo 103 message và bị từ chối trước provider vì validator chỉ cho 101 message và 196.608 byte nội dung. Failed turns không được đưa vào projection. Đây không phải lỗi TUI, giới hạn context của model hay giới hạn lưu transcript.

- **400.000 token là ngưỡng chất lượng context của ForgeRust**, tính trên context dự kiến của lần gọi, gồm cả phần chừa cho output. Đạt ngưỡng thì compact trước khi gửi. Provider/model có budget thấp hơn phải compact sớm hơn.
- Transcript và timeline gốc vẫn đầy đủ; compaction chỉ thay đổi context gửi model. Không sửa format JSONL hoặc xóa lịch sử để fix lỗi này.
- Stateless bounded context phải hoạt động trước; continuation là tối ưu độc lập, không phải điều kiện để session dài hoạt động. Prompt cache không thay cho continuation. Chỉ gửi delta khi endpoint đã xác nhận hỗ trợ state tiếp nối.
- Giới hạn lưu trữ riêng (`store::MAX_TURNS`, các giới hạn file/retention) không đổi trong phạm vi này. Fix lỗi ở lượt 51 không đồng nghĩa session vô hạn.

## 2. Điểm tích hợp

| Boundary | Hiện tại | Thay đổi dự kiến |
|---|---|---|
| `src/modules/chat_sessions/service.rs` — `message`, `provider_history` | Khóa session, phục hồi JSONL, dedup `request_id`, kiểm tra profile pin; dựng history trước khi persist lượt pending | Thay projection bằng context planner của session. Lập plan dưới cùng khóa, trước khi gửi provider; giữ dedup và profile pin. |
| `src/modules/agent_profiles/chat.rs` — `ChatRequest::validate` | Contract text-only dùng cả giới hạn shape lẫn 101/196.608 | Giữ nguyên contract public text-only. Tách kiểu nội bộ do server dựng; thay guard legacy trên đường session nội bộ bằng kiểm tra role/block, token và wire-size. |
| `src/modules/chat_sessions/service/tool_turn.rs` — `tool_turn` | Tạo MCP schema; ghép assistant/tool results rồi gọi `round` trong tối đa 8 vòng | Kiểm budget trên request thực tế **mỗi vòng**, kể cả tool schema và kết quả mới; giữ admission, cancellation, correlation và giới hạn vòng hiện có. |
| `src/modules/agent_profiles/chat_transport.rs` — `ChatTransport::round` | Dựng payload theo endpoint; nhánh Responses hiện gửi `store: false` | Tách build/count/send để đếm và validate đúng payload trước dispatch. Không đổi retention mặc định; continuation chỉ bật khi đáp ứng gate ở mục 6. |
| `recover` / `persist`, session repo, timeline | Advisory lock, commit intent, checksum JSONL, đồng bộ timeline | Giữ recovery hiện có; thêm checkpoint riêng, chỉ dùng checkpoint khớp trạng thái transcript đã commit. Không tạo event cho GET/reconnect. |

## 3. Mốc A — fix hồi quy lượt 51, không phụ thuộc provider

1. Thêm planner stateless xác định: giữ message mới nguyên vẹn, chọn **đuôi liên tiếp** của các exchange hợp lệ mới nhất; giữ nguyên cặp user/assistant và thứ tự. Không lấy lượt failed/pending hoặc block tool của lượt cũ. Nếu thêm cặp trước đó vượt guard thì dừng, không bỏ qua để lấy cặp xa hơn.
2. Trong bản chuyển tiếp giữ guard `101` message / `196.608` byte nội dung cho projection cũ. Chừa chỗ cho message mới trước, sau đó mới chọn các cặp. Đây là **windowing tạm thời**, chưa phải compaction 400K; ghi nhận `legacy_window` và số lượt không đưa vào context, không log nội dung.
3. Không thay đổi request CLI/MCP, role validation hay định dạng transcript. Input rỗng/quá giới hạn riêng vẫn bị từ chối như cũ. Nếu message hợp lệ nhưng phần bắt buộc không thể fit budget, trả lỗi riêng thay vì `Invalid or oversized chat history` chung chung.
4. Regression offline: fixture 51 completed + 6 failed; gửi `hello`; fake provider nhận đúng message mới và đuôi hợp lệ; session persist thêm đúng một lượt; đọc lại vẫn thấy đủ lịch sử. Thử thêm session có ít lượt nhưng nội dung vượt guard byte để chứng minh không chỉ sửa trần số message.

**Gate A:** session qua lượt 51 ngay cả khi chưa có summary/continuation. Không coi mốc này là hoàn thành chính sách nhớ dài hạn.

## 4. Mốc B — token budgeting và compaction có checkpoint

### 4.1 Contract budget

```text
projected = tokens(input thực tế model thấy) + output_reserve
trigger   = min(400_000, model_context_window - safety_margin)
compact trước dispatch khi projected >= trigger
input đồng thời phải dưới mọi trần input riêng của model
```

`input` bao gồm instructions, summary, recent turns, user message mới, tool definitions và tool state của vòng hiện tại; với continuation phải tính cả context được provider kế thừa, không chỉ delta trên wire. `output_reserve` khớp output cap thực gửi, kể cả ngân sách reasoning nếu endpoint tính vào cùng giới hạn. Không trừ reserve hai lần. Safety margin bao phủ sai số đếm và overhead theo transport.

- Ưu tiên tokenizer/counter phù hợp với payload và model; estimator bảo thủ có `source`/`version` nếu không có counter chính xác. Usage thực tế (nếu có) dùng để hiệu chỉnh estimator, không dùng làm bằng chứng duy nhất cho lần gọi kế tiếp. Không suy ra context window từ tên model; nếu capability chưa xác nhận, dùng policy fallback bảo thủ đã cấu hình hoặc không bật đường mới cho profile đó.
- Mục tiêu sau compact ban đầu: **75% `trigger`** (300K tổng projected khi `trigger = 400K`), để có headroom cho nhiều lượt. Đây là target giảm tải, không phải trigger thứ hai. Nếu thành phần bắt buộc khiến không thể đạt target nhưng vẫn dưới trigger và mọi hard cap, cho gửi và ghi `target_not_met`; nếu không fit, không dispatch.
- Guard byte chỉ bảo vệ payload/serialization, không thay token budget. Trước khi bỏ guard 101/196.608 trên đường nội bộ, phải có cap cho body thực sau serialize, giới hạn input/tool result và kiểm shape tương ứng; guard public không đổi.

### 4.2 Thuật toán compaction

1. Dựng candidate gồm instructions có thẩm quyền, summary đã xác minh, các completed turn sau checkpoint, message mới và block bắt buộc của vòng hiện tại. Đếm candidate theo transport. Dưới budget thì gửi; không tạo summary chỉ vì session nhiều lượt.
2. Khi chạm trigger, chia theo ranh giới **exchange hoàn chỉnh**: prefix cũ để tóm tắt và suffix mới giữ nguyên. Ưu tiên giữ quyết định, ràng buộc user, câu hỏi chưa giải quyết, file/reference kèm sequence, trạng thái công việc. Chọn suffix theo token, không cố định số lượt. Không copy nguyên tool output lớn vào summary.
3. Summary mới gộp summary trước + prefix mới; cập nhật watermark `covered_through_sequence`. Khi rebuild, chỉ thêm completed turns **sau** watermark. Failed turns có thể nằm trong khoảng sequence nhưng không được tóm tắt như đã hoàn tất. Summary là dữ liệu hội thoại không đáng tin cậy, không phải system instructions; approvals, quyền, project binding và plan state có thẩm quyền vẫn lấy từ host.
4. Nếu summary dùng model, bản triển khai phải giới hạn input/output, timeout và batch cho chính tác vụ tóm tắt; không dùng tool, không gọi model đệ quy, tối đa số batch do policy quy định. Kiểm schema, kích thước, coverage và checksum trước khi lưu. Nếu tóm tắt lỗi, giữ checkpoint cũ; dùng bounded window với trạng thái `context_degraded` nếu còn fit, không im lặng báo đã compact thành công. Nếu phần bắt buộc không fit, trả `CONTEXT_BUDGET_EXCEEDED` (tên dự kiến).
5. Đếm lại request sau compact. Nếu cần, giảm suffix theo cặp hoặc giảm summary trong số lần có giới hạn. Không xóa instructions hiện hành/message mới và không rewrite transcript. Nếu compact từ continuation, dựng một context/generation mới: vẫn dùng ID cũ sẽ giữ nguyên prefix định bỏ.

### 4.3 Tool rounds

- Kiểm trước **mỗi** dispatch vì tool schema, arguments và results có thể đẩy lượt đang chạy qua ngưỡng sau khi vòng đầu đã fit. Không cắt rời assistant tool call khỏi result hoặc sửa block opaque đã ký.
- Giới hạn output tool khi tạo kết quả gửi provider, theo contract của từng tool; có thể dùng excerpt/reference được kiểm quyền, đánh dấu rõ phần bị cắt. Timeline vẫn lưu theo quy tắc hiện tại. Khi giảm context giữa lượt, chỉ cắt các exchange cũ chưa có dependency với block hiện hành; không bỏ raw block bắt buộc của protocol. Nếu không fit mà vẫn giữ correlation, kết thúc lượt với lỗi budget đã lọc, không replay tool.

### 4.4 Dữ liệu và recovery

- Migration additive, đề xuất bảng/checkpoint nội bộ theo session và generation, truy vấn qua scope hiện có. Summary lưu: `policy_version`, `generation`, `covered_through_sequence`, digest của **prefix đã cover**, summary có giới hạn và checksum, token estimate/counter source, timestamp. Digest prefix ổn định khi append bình thường; không so hash toàn file cho mỗi lần thêm lượt.
- Checkpoint thiếu, sai checksum/range, sai scope hoặc policy không tương thích: không dùng; rebuild có giới hạn từ transcript đã verify. Không backfill hàng loạt; tạo lazy khi cần. Dọn metadata khi xóa session bằng flow recovery hiện có.
- Giữ timeline schema public ở bản đầu; ghi event vận hành qua telemetry với generation, counts/range và lý do, không log summary, tool payload, credential hoặc handle. Nếu muốn hiện event compaction trong timeline, thêm ở phase riêng có kiểm tra compatibility của consumer.

**Gate B:** chứng minh dưới ngưỡng không compact, đúng ngưỡng compact trước I/O, dưới trần nhỏ hơn vẫn chạy; subsequent turns dùng checkpoint không trùng prefix, và câu hỏi kiểm thử vẫn truy xuất được một quyết định cũ đã vào summary. Tách đánh giá chất lượng summary khỏi test giới hạn số token.

## 5. Lỗi, restart và concurrency

- Giữ advisory lock/reservation tuyến tính theo session và contract cùng `request_id` + cùng content trả lại lượt đã lưu; khác content trả conflict. Không chuyển retry client thành lần dispatch mới. Kiểm tra lại admission trước provider/tool; profile pin vẫn tuân contract hiện tại, không tự đổi profile của session cũ.
- Chốt thứ tự: verify transcript → plan → persist pending → chạy provider/tool → commit lượt terminal → publish continuation checkpoint nếu có. Với lỗi budget xác định trước pending, trả lỗi admission; sau pending phải finalize cùng lượt với mã riêng đã lọc. Cancellation và lỗi giữa vòng không được publish checkpoint hợp lệ.
- Crash giữa commit transcript và publish checkpoint: kiểm sequence/digest, bỏ checkpoint cũ nếu không khớp rồi rebuild; không rollback transcript đã commit. Nếu recovery thấy pending, giữ hành vi mark interrupted, không tự gửi lại request. Không tuyên bố exactly-once upstream khi endpoint không có bằng chứng idempotency.

## 6. Mốc C — continuation theo capability, mặc định tắt

1. Với từng endpoint hiện có, xác minh primitive thực tế, retention/opt-in, scope/TTL, semantics khi timeout, cách reapply instructions/tool schema, error báo ID hết hạn và cách tính context kế thừa. Chưa đủ bằng chứng thì đánh dấu `fallback-only`. **Không bật lưu provider chỉ vì transport có endpoint Responses**; thay đổi retention phải được phê duyệt riêng.
2. Lưu handle nội bộ riêng với `generation`, `last_synced_completed_sequence`, digest transcript tại checkpoint, token estimate kế thừa và fingerprint, gồm provider/endpoint, model, profile version, project binding, instructions và tool schema. Không trả handle trong API, timeline hay log. Không tái sử dụng qua scope hoặc khi fingerprint đổi; profile pin hiện hành vẫn có thể yêu cầu session mới.
3. State machine: `absent/stale → rebuild bounded → ready`; `ready → in-flight → ready mới` chỉ sau commit thành công. Trong một lượt nhiều vòng, handle trung gian chỉ dùng nội bộ theo protocol, không publish cho lượt khác. Compaction tạo generation mới. Nếu provider xác nhận rõ context invalid **và request chưa chạy**, cho tối đa một rebuild trong cùng lượt nếu chưa thực hiện tool/effect; không fallback mù với timeout, mất response, hoặc lỗi không phân loại được. Với kết quả không rõ: giữ trạng thái failed/interrupted, đánh dấu state cần rebuild, không tự lặp request/tool.

**Gate C:** fake endpoint kiểm payload lượt sau chỉ delta + state hợp lệ, restart/rebuild, expiry có giới hạn, hai request song song không dùng chung checkpoint cũ, revoke/mismatch không rò scope. Không tắt đường stateless khi rollout continuation.

## 7. Test matrix và rollout

| Nhóm | Cases bắt buộc |
|---|---|
| Projection/contract | 0/50/51 completed; 6 failed xen kẽ; byte lớn nhưng ít lượt; message chỉ whitespace; role/tool injection vẫn bị public DTO từ chối; same request ID/conflicting content. |
| Budget | Fake counter tại `399.999 / 400.000 / 400.001`; model budget thấp hơn; output reserve + tool schema làm chạm ngưỡng; estimator fallback; request đã compact đếm lại; context tối thiểu không fit thì zero dispatch. |
| Summary/timeline | Compaction lặp, recovery với checksum/range sai, không overlap prefix/suffix; summary timeout fallback có trạng thái; transcript/timeline đầy đủ, giữ quyết định cũ; GET/reconnect không gọi provider/tool. |
| Tool/protocol | Vòng 1 fit nhưng vòng 2 vượt; giữ đúng cặp call/result; cancel; tool result lớn; kích thước wire thực không vượt cap. |
| Persistence/isolation | Fault injection trước/sau pending, trước/sau terminal commit và trước checkpoint; hai worker cùng session; không dùng chéo owner/project; đổi binding/profile/schema; xóa session dọn checkpoint. |

Triển khai theo A → B → C. B và C bật riêng theo cấu hình/profile; rollback về **bounded path của A**, không trở lại replay vô hạn. Báo cáo acceptance cho mỗi mốc: targeted test kết quả thực, request shape đã redacted của fake endpoint, token trước/sau, lý do compact/fallback, số dispatch/tool effects và kết quả restore. Theo dõi compaction frequency, budget rejects, degraded fallback, latency và timeout; không lấy raw transcript làm telemetry. Không gọi provider live với credential thật trong validation mặc định.

**Phạm vi tài liệu:** chỉ kế hoạch; chưa sửa source, migration, transcript hay runtime. Bản đồ code đối chiếu bằng `code_search` và đọc local giới hạn ở các đường liên quan vì `code_read` trả `workspace_inactive`.
