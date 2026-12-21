# Kế hoạch sửa giới hạn chat session

Ngày đối chiếu: 2026-12-20
Trạng thái: `PARTIAL` — Phase 0–3 đã triển khai và có targeted/disposable evidence; Phase 4 provider continuation/auto-resume đã có production path và test matrix, còn full regression/Remote CI/process-level crash evidence. Báo cáo: [fix-session-limit-rp.md](fix-session-limit-rp.md).

## 1. Mục tiêu thực tế

Mục tiêu của bản sửa là để một session dài tiếp tục chat được khi **context gửi provider vượt giới hạn projection hiện tại**, mà không:

- xóa hoặc sửa transcript gốc;
- làm mất timeline tool call/tool result;
- replay tool/effect đã chạy;
- biến lỗi integrity thành lỗi context;
- giả định mọi provider/model đều có context window 400K token.

Đây là vấn đề **xây request context cho provider**, không phải giới hạn số lượt được lưu trong session.

## 2. Hiện trạng đã xác minh

### 2.1 Điểm fail hiện tại

`provider_history()` trong `src/modules/chat_sessions/service.rs` đang:

1. lấy toàn bộ turn `completed` có assistant content;
2. nối user message mới;
3. gọi `ChatRequest::validate()`;
4. mới cho phép provider I/O.

`ChatRequest::validate()` hiện giới hạn tổng `content` ở:

```text
HISTORY_BYTES = 196_608 bytes
```

Ngoài ra nó yêu cầu history:

- không rỗng;
- số message lẻ;
- role xen kẽ `user`, `assistant`;
- content không rỗng.

Vì vậy session có thể fail **trước khi provider gọi tool** nếu toàn bộ completed history vượt 196.608 bytes.

### 2.2 Những giới hạn không phải nguyên nhân chính

- `message_store::MAX_TURNS = 1000` là giới hạn lưu transcript, không phải giới hạn provider context.
- Tool calls trong `tool_turn()` hiện chạy tuần tự, không phải parallel dispatch.
- Continuation sidecar hiện có phục vụ recovery/resume theo round/tool; nó không compact history và không làm giảm payload gửi provider.
- Timeline/checksum/CAS là integrity layer. `TIMELINE_CONFLICT` phải được điều tra riêng, không xử lý bằng cách cắt history.
- Session advisory lock bảo vệ lifecycle mutation; không phải context budget.

### 2.3 Những thứ chưa có

Runtime hiện chưa có:

- token counter/tokenizer theo provider/model;
- `model_context_window` được xác minh;
- `output_reserve` và `safety_margin`;
- bounded history projection;
- summary/checkpoint compaction;
- provider continuation capability contract.

Con số `400.000 token` hiện chỉ là mục tiêu/policy có thể cân nhắc, **chưa phải hành vi runtime và không được dùng làm căn cứ duy nhất để sửa code**.

## 3. Chiến lược được chọn

Triển khai theo thứ tự:

```text
Phase 0: khóa contract và reproduction
    ↓
Phase 1: bounded projection — sửa lỗi hiện tại
    ↓
Phase 2: token budget — đo payload thật
    ↓
Phase 3: summary compaction — mở rộng session dài (checkpoint additive đã bắt đầu)
    ↓
Phase 4: provider continuation — chỉ khi capability được chứng minh
```

Không bắt đầu bằng compaction model-generated. Nếu chưa có projection deterministic và recovery contract, compaction dễ che lỗi hoặc làm mất ngữ cảnh.

## 4. Phase 0 — reproduction và contract

### 4.1 Reproduction bắt buộc

Tạo fixture/fake provider không dùng credential thật với các trường hợp:

1. session có ít lượt nhưng content dài hơn 196.608 bytes;
2. session có nhiều completed exchange, history vượt guard;
3. failed/pending turn xen kẽ completed turn;
4. provider trả tool call rồi tool trả lỗi;
5. lỗi ghi timeline/checksum trong lúc tool chạy;
6. request retry cùng `request_id` và cùng content;
7. cùng `request_id` nhưng content khác;
8. hai request cùng session.

Mỗi case phải xác nhận riêng:

- có dispatch provider hay không;
- có gọi tool hay không;
- transcript sau request;
- timeline event sau request;
- error code cuối cùng.

### 4.2 Contract cần giữ

- Transcript gốc là durable source of truth.
- Chỉ các exchange hợp lệ mới được đưa vào provider history.
- Pending/failed turn không được giả làm completed context.
- Tool call và tool result phải giữ quan hệ tương ứng.
- Không retry tool có side effect chỉ vì context request không fit.
- Context failure phải xảy ra trước provider dispatch và có error code riêng, không dùng `TIMELINE_CONFLICT`.

## 5. Phase 1 — bounded projection, sửa lỗi chính

Đây là phần cần triển khai đầu tiên.

### 5.1 Thiết kế

Thêm một planner thuần, deterministic, không ghi database và không gọi provider:

```text
completed transcript
    ↓
select valid user/assistant exchanges from newest to oldest
    ↓
reserve space for the new user message
    ↓
build suffix within legacy byte budget
    ↓
ChatRequest::validate()
    ↓
provider dispatch
```

Planner phải:

- giữ user message hiện tại;
- giữ exchange theo cặp user/assistant, không cắt giữa cặp;
- ưu tiên exchange mới nhất;
- giữ thứ tự gốc sau khi chọn suffix;
- bỏ qua failed/pending turn khỏi provider context;
- không thay đổi transcript lưu trữ;
- trả kết quả “không fit” nếu chính user message bắt buộc đã vượt budget.

Không chọn các message xa hơn để bỏ qua exchange mới hơn. Nếu exchange gần nhất không fit, dừng lấy history cũ, không nhảy qua để lấy lượt xa hơn. Vẫn gửi user message mới nếu phần bắt buộc fit; ghi `context_degraded=true`. Chỉ báo lỗi context khi phần bắt buộc không fit.

### 5.2 Boundary code dự kiến

- `src/modules/chat_sessions/service.rs::provider_history` — chuyển từ “all completed history” sang gọi planner.
- Module mới, ví dụ `src/modules/chat_sessions/context.rs` — chứa selection/budget logic thuần.
- `src/modules/agent_profiles/chat.rs` — giữ `ChatRequest::validate()` như contract serialization hiện tại; không nhồi summary/tool block vào DTO text-only.
- `src/modules/chat_sessions/service/tool_turn.rs` — dùng cùng policy khi round sau thêm assistant text/tool result.

Không thay `HISTORY_BYTES` bằng một con số 400K trong phase này. Bounded projection phải là compatibility fix trước khi thay đổi policy provider.

### 5.3 Acceptance của Phase 1

- Session có history vượt 196.608 bytes vẫn gửi được suffix hợp lệ.
- Transcript API vẫn trả đủ lịch sử gốc.
- Tool call không bị replay do projection.
- Tool failure vẫn lưu `ToolResult` lỗi và finalize turn theo contract.
- Nếu context bắt buộc không fit: zero provider dispatch, error code riêng.
- Test xác nhận 0, 50, 51 và nhiều hơn completed exchanges; failed/pending xen kẽ.

## 6. Phase 2 — token budget trước provider dispatch

Sau khi Phase 1 ổn định, thêm budget theo payload thực tế.

### 6.1 Payload phải được tính

Counter/estimator phải bao gồm những gì model thực sự nhận:

- instructions;
- projected history;
- user message mới;
- MCP tool definitions/schema;
- tool call arguments;
- tool results của round hiện tại;
- output reserve/reasoning reserve nếu provider dùng.

Không dùng riêng số byte transcript để gọi đó là token budget.

### 6.2 Policy

```text
projected_tokens = count(actual payload) + output_reserve
trigger = min(policy_limit, verified_model_window - safety_margin)
```

Quy tắc:

- `verified_model_window` phải đến từ capability/config đáng tin cậy;
- nếu chưa biết capability, dùng fallback bảo thủ;
- `policy_limit = 400_000` chỉ là ceiling cấu hình nếu model thật sự hỗ trợ;
- sau mỗi projection/compact phải count lại;
- guard byte/JSON vẫn giữ nguyên như hard safety cap;
- nếu phần bắt buộc không fit, không dispatch provider.

Estimator phải ghi source/version nội bộ để phân biệt estimate với usage provider trả về. Không log prompt, tool arguments, credentials hoặc transcript raw.

## 7. Phase 3 — summary compaction có checkpoint

Chỉ mở phase này sau khi bounded projection và token budget đã có test ổn định.

### 7.1 Cách compact

Khi payload vượt token trigger:

1. giữ recent raw exchanges;
2. chọn prefix cũ ở ranh giới exchange hoàn chỉnh;
3. tạo summary giới hạn kích thước và có schema;
4. giữ watermark `covered_through_sequence`;
5. build lại payload từ summary + recent raw exchanges + user mới;
6. count lại payload trước dispatch.

Summary không được chứa pending/failed turn như thể đã hoàn tất. Tool call/result đang tương quan không được bị cắt giữa chừng.

### 7.2 Checkpoint

Checkpoint phải có tối thiểu:

```text
policy_version
generation
session/project/owner scope
covered_through_sequence
prefix_digest
summary_checksum
token_estimate
counter_source
```

Checkpoint phải được lưu additive, không sửa/xóa transcript. Chỉ publish checkpoint sau khi summary và watermark đối chiếu được với transcript/checksum hiện tại.

### 7.3 Recovery

- Checkpoint thiếu/sai checksum/sai scope/sai policy: bỏ qua và rebuild bounded.
- Crash trước publish checkpoint: transcript đã commit vẫn giữ nguyên.
- Checkpoint stale không được dùng cho provider context.
- Không backfill toàn bộ session cũ khi chưa cần; tạo lazy theo request vượt budget.

## 8. Phase 4 — provider continuation, để sau phạm vi fix này

Phần resume/continuation không thuộc `fix-session-limit` tối thiểu. Code hiện đã có continuation sidecar, checksum/CAS và các điều kiện kiểm tra resume an toàn, nhưng chưa có recovery runner hoàn chỉnh để tự khởi động lại agent. Vì vậy phase này chỉ được ghi nhận như một hạng mục sau, không dùng làm điều kiện để giải quyết lỗi history vượt giới hạn.

Khi quay lại hạng mục này, chỉ triển khai nếu provider endpoint có capability contract được xác minh về:

- retention và TTL;
- scope của handle;
- model/instructions/tool schema kế thừa;
- expiry/error semantics;
- behavior khi handle invalid.

Handle phải gắn với session/project/owner, provider/model, profile version, tool schema fingerprint và transcript watermark. Khi continuation invalid, rebuild từ transcript/summary tối đa một lần và không replay effect không đảo ngược.

Không bật continuation chỉ vì provider có trường `store` hoặc tên endpoint gợi ý stateful behavior.

## 9. Phân biệt error và failure ordering

| Tình huống | Kết quả mong muốn |
|---|---|
| History vượt legacy byte guard nhưng suffix còn fit | Projection rồi dispatch provider |
| User message bắt buộc tự vượt budget | Context budget error, zero dispatch |
| Tool trả lỗi | Ghi tool result lỗi, finalize turn với tool error |
| Lỗi timeline/checksum | `TIMELINE_CONFLICT`, không gọi đó là context limit |
| Session lock bận | `SESSION_BUSY`, không gọi provider/tool |
| Provider context vượt token budget sau projection | Compact/fallback; nếu không fit thì zero dispatch |
| Checkpoint stale/corrupt | Bỏ checkpoint, rebuild từ transcript đã verify |

## 10. Lộ trình code đề xuất

### Bước 1 — chốt dữ liệu đầu vào và error contract

- Giữ `message_store`/message file là transcript canonical; không sửa hoặc cắt dữ liệu đã lưu.
- Dùng timeline để giữ tool call/result và kiểm tra integrity, nhưng không đưa toàn bộ progress timeline vào provider history.
- Định nghĩa lỗi riêng cho `CONTEXT_BUDGET_EXCEEDED`; không dùng `TIMELINE_CONFLICT`, `SESSION_BUSY` hoặc tool error cho trường hợp này.
- Xác định rõ provider dispatch bắt đầu ở đâu để test được zero-dispatch.

### Bước 2 — thêm context planner thuần

Tạo module, dự kiến `src/modules/chat_sessions/context.rs`, với API thuần kiểu:

```text
plan_provider_context(completed_turns, current_user, budget) -> ContextPlan
```

Planner phải:

- nhóm user/assistant thành exchange hoàn chỉnh;
- giữ tối đa 5 exchange hoàn chỉnh gần nhất;
- không cắt giữa tool call và tool result;
- bỏ pending/failed khỏi context;
- bảo toàn thứ tự;
- trả `ContextBudgetExceeded` nếu message hiện tại tự không fit;
- không đọc/ghi database, file, timeline hoặc gọi provider.

### Bước 3 — nối planner vào message path

Sửa `provider_history()` và các round tiếp theo trong `tool_turn` để dùng cùng policy projection. Giữ `ChatRequest::validate()` như guard cuối cho payload legacy. Không đổi `HISTORY_BYTES` thành `400K` ở bước này.

### Bước 4 — test bằng fake provider

Thêm test cho:

- history vượt 196.608 bytes nhưng suffix tối đa 5 exchange còn fit;
- pending/failed xen kẽ;
- tool call/result giữ đúng cặp;
- tool failure vẫn ghi timeline/result đúng contract;
- user message tự vượt budget → không dispatch;
- `TIMELINE_CONFLICT` xảy ra khi integrity hỏng → không bị đổi thành context error;
- `SESSION_BUSY` → không provider/tool;
- retry request ID và project/session isolation.

### Bước 5 — rollout bounded projection

- bật sau feature flag hoặc policy cấu hình rõ ràng;
- metrics chỉ ghi bucket: projection applied, byte/token estimate, fallback reason, dispatch count, context-vs-timeline error;
- không log transcript, tool arguments, credentials hoặc raw provider payload;
- theo dõi tỷ lệ zero-dispatch và lỗi mới trước khi mở rộng policy.

### Bước 6 — token budget sau khi projection ổn định

Chỉ sau khi bounded projection có test và telemetry ổn định mới thêm token estimator cho instructions, history, tool schema, tool result và output reserve. Khi đó mới đánh giá policy 400K theo capability model/provider. Không triển khai compaction hoặc continuation trong bản fix tối thiểu.

### Test matrix

- Projection: 0/5/>100 completed exchanges; content dài; failed/pending xen kẽ.
- Tool lifecycle: success, error, cancellation, timeout, output lớn; không replay tool.
- Timeline: checksum/CAS mismatch, pending turn, terminal persist; không mất transcript đã commit.
- Idempotency: cùng request ID/cùng content; request ID khác content phải conflict.
- Isolation: owner/project/session/profile/schema khác nhau.
- Provider: fake endpoint, payload redaction, zero-dispatch assertion; không gọi provider thật mặc định.

## 11. Hạng mục để sau

- Summary compaction có checkpoint/watermark/checksum.
- Agent tự tạo summary có schema và giới hạn kích thước.
- Provider continuation và automatic resume từ safe boundary.
- Recovery runner cho continuation sidecar.

Các hạng mục này không được làm lẫn vào bounded projection vì chúng có failure mode và acceptance contract khác.

## 12. Definition of Done cho `fix-session-limit` tối thiểu

Bản sửa tối thiểu được coi là hoàn thành khi:

- lỗi history vượt `196.608` bytes không còn chặn session nếu suffix hợp lệ còn fit;
- provider chỉ nhận context hợp lệ, bounded và đã validate;
- transcript/timeline gốc không bị cắt hoặc rewrite;
- tool không bị replay do projection/retry;
- `TIMELINE_CONFLICT`, `SESSION_BUSY` và context budget error không bị trộn mã;
- có test fake provider chứng minh zero dispatch khi context bắt buộc không fit;
- tài liệu runtime không tuyên bố 400K đã được triển khai nếu chưa có token counter/capability evidence.

**Phạm vi:** các mục Phase 2–4 vẫn là kế hoạch. Evidence Phase 0–1 được ghi riêng trong báo cáo, không dùng targeted PASS để đóng acceptance toàn bộ.


## Quyết định owner — 2026-12-20, triển khai Phase 0–1

- Context đầu lượt giữ tối đa **5 exchange user–agent hoàn chỉnh gần nhất**, nằm trong guard 196.608 byte; message mới được chừa chỗ trước.
- Các tool call/result thuộc lượt hiện tại bắt đầu trên projection năm lượt đó và tiếp tục giữ nguyên thứ tự/correlation. Không áp giới hạn năm message hoặc năm tool round; không cắt chuỗi protocol đang hoạt động.
- Dừng chọn history tại exchange gần nhất không vừa; không nhảy qua lấy exchange xa hơn. Nếu message mới vẫn fit thì dispatch với `context_degraded`; không fit phần bắt buộc thì `CONTEXT_BUDGET_EXCEEDED`, zero dispatch.
- Đây là bounded projection, chưa phải compaction hay nhớ dài hạn. Nội dung ngoài năm lượt vẫn nằm nguyên trong message_file; chưa có summary tự động cho chúng.
- Provider continuation handle và auto-resume server là hai tính năng riêng. Cả hai ngoài scope Phase 0–1 này.
- Policy nội bộ hiện chốt cố định `recent_three_v1`: mỗi message lấy ba exchange hoàn chỉnh gần nhất; không thêm flag/profile field trong bản tối thiểu. Summary checkpoint chỉ bổ sung prefix cũ đã xác thực khi session đủ dài.
- Phase 0–1 giữ guard kích thước chuỗi tool đang chạy có sẵn, nhưng báo lỗi context riêng khi vượt. Token counting, budget payload thực/model, summary checkpoint và continuation provider thuộc Phase 2–4.

Làm rõ theo owner: năm exchange là cửa sổ history cũ trong context, không phải giới hạn request, turn, tool call hay provider round. Phase 0–1 không thêm trần đếm tác vụ hoặc đổi giới hạn lưu trữ hiện có.

## Phase 2 — contract triển khai budget (2026-12-20)

- Kiểm tra body JSON hoàn chỉnh của chat tool round trước HTTP dispatch, trên cả Anthropic Messages và OpenAI Responses. Bao gồm history, tool schema/description, arguments/results, model/output parameters và effort hiện có.
- Estimator `serialized_utf8_byte_upper_estimate_v1`: mỗi byte JSON serialize tính một đơn vị token ước lượng, cộng 1.024 allowance protocol và output reserve lấy từ `max_tokens`/`max_output_tokens`. Đây là heuristic bảo thủ, **không phải tokenizer chính xác hoặc chứng minh upper bound cho mọi gateway**. JSON escaping/metadata có thể bị tính dư.
- Khi chưa có capability: fallback trigger policy **262.144 đơn vị ước lượng**, không coi đây là context window thật. Không thêm giới hạn request/turn/tool round hoặc timeout.
- Capability do operator xác minh và cấu hình trong environment của server qua `FORGERUST_CHAT_CONTEXT_CAPABILITIES`, JSON array các record `{ "endpoint": "https://gateway.example/v1/messages", "model": "exact-model-id", "context_window": 200000 }`. Match chính xác endpoint/model; không khớp thì dùng fallback, trùng hoặc config sai thì báo lỗi trước dispatch. Đây là dữ liệu host tin cậy; model không cấp capability cho chính nó.
- Có capability thì trigger bằng `min(400000, context_window - 8192)`; projected estimate bằng serialized byte estimate + protocol allowance + output reserve. Đúng trigger đã bị từ chối; guard wire 8 MiB hiện có vẫn giữ riêng. OpenAI reasoning dùng chung output cap đã gửi; không tự thêm cap reasoning mới.
- Phase 2 không cắt tool chain, không thay summary/checkpoint hoặc tự retry provider/tool. Vượt trigger trả `CONTEXT_BUDGET_EXCEEDED`; tự compact/rebuild cần Phase 3. Prefix năm lượt cũ vẫn chọn theo Phase 1 và guard legacy.
- Fallback không bảo đảm phù hợp mọi model nhỏ; operator phải cấu hình capability đúng nếu model/window thấp hơn. Chưa có usage calibration hoặc counter chính xác từ provider trong phase này.
