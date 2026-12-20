# Phase N6 — Revision 5: Bổ sung bằng chứng cleanup và chuẩn bị live acceptance

## Trạng thái đầu vào

Theo [báo cáo R4](revision-4-rp.md), dedicated CLI executable `cfg(test)` đã PASS A/B/C offline. Đây không phải binary production. B đã xác nhận stage/readback và disk không đổi, nhưng chưa có probe độc lập sau close. C đã xác nhận SIGINT khi provider SSE còn pending **sau** khi RPC hoàn tất; không có bằng chứng drain/receipt cho RPC còn chạy từ chính ca đó. N6 vẫn `PARTIAL`; live A/B/C chưa chạy.

R5 bổ sung đúng hai bằng chứng offline trên, rồi chuẩn bị đường chạy binary production. Không làm lại seam/test suite R4, không đổi ACP `claude`/`codex`, không fallback giữa ACP và native, không thêm Responses vào N6. Native giữ Anthropic Messages `POST /v1/messages`, `anthropic-version: 2023-06-01` và auth hiện hành.

## 1. Xác định điểm sửa

Load ForgeRust skill trước khi code. Dùng `code_search(include_related: true)` → `code_read` kèm SHA để đối chiếu fixture R4, `BoundMcpSession`, owner của overlay, dispatcher admission/revoke/receipt, `agent_native` và collector. Search/read lại các symbol/test bị ảnh hưởng sau sửa; chỉ dùng `file_read` hẹp theo fallback và ghi trong report. Ưu tiên mở rộng fixture/collector; helper mới để test không được lọt vào tool catalog, CLI flag hay env production. Comment Anh–Việt theo quy ước repo.

Dùng fixture project/actor/schema riêng, root dưới `.forgerust/tmp`; không dùng project 10 hoặc DB user ứng dụng. Seed bằng FileService và index qua parser/repository production, không chèn symbol/graph trực tiếp. Await cleanup cả khi assertion fail; chỉ dọn tài nguyên fixture sở hữu.

## 2. B — Kiểm tra discard độc lập sau close

- Mở rộng ca B trên dedicated executable R4. Harness giữ probe read-only ở host tới đúng workspace/session overlay, không giữ thêm owner/lease làm chậm cleanup. Kiểm tra cùng entry đã stage tồn tại trước close; tiếp tục dùng `file_read` qua session để chứng minh readback nguồn overlay.
- Sau khi await owner close/discard, dùng probe xác nhận entry thực sự không còn. Không coi permission denied, session không còn truy cập được, handle bị lỗi hoặc chỉ có `session_closed` là bằng chứng discard. Kiểm tra snapshot disk độc lập qua host FileService trước stage và sau close: content và checksum không đổi. Không gọi `edit_commit`; catalog model không chứa tool này.
- Chỉ xuất boolean/checksum bounded. Không đưa path, content hay payload vào observer/report. Nếu không thể quan sát state thật mà không đổi ownership hoặc policy, báo giới hạn; không thêm tool/flag production để lấy evidence.

## 3. C — Regression riêng cho RPC còn in-flight

Giữ tên/phạm vi riêng cho hai ca: **C-SSE** (R4, hủy khi provider stream pending) và **C-RPC** (R5, hủy khi RPC đã admit nhưng chưa terminate). C-RPC là test offline trên production bridge/dispatcher với barrier test-only tại một tool vô hại; không cần ép live chạy DB query đang giữ lock.

1. Đợi xác nhận dispatcher đã admit một invocation thật và operation đang dừng ở barrier trước khi yêu cầu cancel. Dùng channel/latch bounded, không sleep để điều phối. Với test child, chỉ signal PID chưa reap do harness sở hữu; regression bridge cấp thấp có thể gọi cancellation API trực tiếp và phải ghi đúng phạm vi.
2. Xác nhận với **cùng** invocation: admission → cancel/revoke → drain bắt đầu; khi operation còn pending, không có termination receipt hoặc `Closed`. Giải phóng barrier để operation thoát qua đường cancellation thực, await termination và kiểm tra receipt đúng identity/trạng thái, sau đó await owner cleanup. Không phát receipt từ barrier/collector. Gate phải chặn publication/admission sau revoke; nếu kiểm tra bằng regression riêng thì báo riêng.
3. Kiểm tra negative path bằng regression sẵn có hoặc bổ sung ca hẹp nếu thiếu: receipt sai invocation hoặc thiếu trusted completion không được nâng thành `Closed`; framing/mismatch vẫn `Unconfirmed`. EOF, event count, hoặc `bridge_call_authorized` không chứng minh termination. Không đổi deadline N4, mở DB privilege hay kill query/worker; không diễn giải cancellation là rollback hoặc bằng chứng mọi DB operation đều hủy được.

## 4. Chuẩn bị binary production và gate live

- Build `forgerust` từ đúng workspace; ghi SHA-256 binary và source manifest của source thực tế, kể cả thay đổi dirty/untracked. Không lấy SHA R4 hoặc HEAD làm đại diện cho binary mới. Giữ config/binding production; không inject fixture pool/factory của dedicated executable. Preflight không mạng: xác minh route native, thiếu key fail-closed, plan fixture binding, collector/deadline và ownership cleanup. Không coi preflight là live PASS.
- Lập bảng evidence theo A/B/C: evidence nào thực sự quan sát được từ binary production và host fixture, evidence nào chỉ có ở loopback. Với live, nếu thiếu nguồn bằng chứng an toàn cho một điều kiện bắt buộc, ghi `BLOCKED` thay vì dùng metadata fake, nới permission hoặc suy từ output. Không ghi raw stdout/transcript, prompt, source, credential, tool input/result hay HTTP payload. Chỉ giữ metadata đã duyệt, bounded, correlated theo invocation. Không hash để thay thế việc kiểm tra ngữ nghĩa của lời giải thích A: đối chiếu các facts tổng hợp định trước trong memory rồi chỉ lưu boolean.
- **Mặc định không chạy live.** Operator phải duyệt trước gateway/model đích, fixture tổng hợp và dữ liệu/tool được gửi, artifact, giới hạn token/timeout, số request tối đa (gồm continuation) cho từng ca/toàn lượt và budget. Không gửi dữ liệu dự án thật. Không thử endpoint live ngoài phạm vi duyệt. Nếu gateway chỉ có `/v1/responses`, dừng `BLOCKED: protocol mismatch`; không chuyển adapter trong N6.

### Checklist chạy khi đã được duyệt

| Ca | Điều kiện phải chứng minh trên binary production |
| --- | --- |
| A — đọc | Search đúng symbol, `code_read` đúng checksum, `file_read` đúng range, tool result khớp invocation và nội dung giải thích đúng fixture; `end_turn`, cleanup và exit thành công. |
| B — stage | Stage và readback từ đúng overlay; snapshot disk FileService độc lập trước/sau không đổi; không model-visible `edit_commit` hoặc publication; xác nhận discard bằng evidence host đáng tin cậy, `end_turn`, cleanup và exit thành công. |
| C — hủy SSE | Delta thật → SIGINT vào child sở hữu → runtime cancel/revoke → drain/receipt **nếu có** RPC đang chờ → cleanup và reap; exit không thành công, không `end_turn`. Không có RPC pending thì không yêu cầu/giả lập drain; thiếu trusted evidence cần thiết phải giữ `Unconfirmed`, không PASS. |

Mỗi ca chạy tối đa một lượt trong phạm vi đã duyệt; không tự retry, dừng nếu hết giới hạn hoặc lỗi preflight/protocol. Ghi số request thực, usage nếu provider trả về, chi phí nếu xác minh được; không gán 0 cho số liệu chưa quan sát. `revision-5-rp.md` cần tách local offline, production preflight, live, và Remote CI; ghi `NOT RUN`, `BLOCKED`, `FAIL`, hoặc `PASS` cho đúng phạm vi. N6 chỉ lên PASS khi cả ba ca live bắt buộc có bằng chứng đầy đủ.

## 5. Validation hẹp

Chạy ca B trên `cargo test --test native_cli_offline` nếu sửa fixture/executable đó; chạy filter chính xác của C-RPC và regression `Unconfirmed` bị ảnh hưởng, chọn tên sau khi xác minh qua index. Chỉ chạy `cargo test --test native_acceptance_harness -- --test-threads=1` nếu đổi collector/contract evidence. Nếu sửa Rust, `cargo check --bin forgerust`, `cargo fmt --all` và `cargo fmt --all --check`; build binary production khi làm preflight. Chạy `git diff --check`. Báo cáo pass/fail/ignored riêng; target `harness=false` báo exit code và số scenario, không cộng vào libtest. Giữ Cargo cache/incremental. Không chạy full suite, N4 DB-lock matrix hay Remote CI mặc định; không cài lại CLI, commit hoặc push khi chưa được yêu cầu.
