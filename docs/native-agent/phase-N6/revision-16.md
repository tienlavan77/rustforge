# Phase N6 — Revision 16: Khóa trạng thái trước live và khắc phục thiếu báo cáo R15

## Trạng thái đầu vào

Yêu cầu là đọc `docs/native-agent/phase-N6/revision-15-rp.md`, nhưng file này **không tồn tại** trong workspace tại thời điểm lập tài liệu. Chỉ có kế hoạch `revision-15.md` và báo cáo R14. Vì vậy R16 không được phép tuyên bố R15 đã chạy, không tự suy live evidence, quota, billing hoặc consent từ kế hoạch R15. Owner/coder cần bổ sung hoặc xác nhận report R15 trước khi nâng trạng thái.

Bằng chứng gần nhất từ R14 vẫn là:

- Operator authentication và production `ReadOnly/Staged` preflight: PASS.
- Cleanup: PASS.
- A/B/C-SSE/C-RPC: chưa chạy.
- Provider requests: `0`.
- Gateway/protocol và upstream hard-quota: chưa có trusted live evidence.
- N6 vẫn `PARTIAL`.

## Mục tiêu R16

1. Khôi phục provenance báo cáo R15 mà không sửa lịch sử hoặc điền số liệu giả.
2. Nếu R15 thực sự chưa chạy, ghi report rõ `NOT RUN`/`NOT VERIFIED` và giữ `PARTIAL`.
3. Nếu owner cung cấp evidence R15 hợp lệ, kiểm tra lại binding binary/source/config, consent, protocol, quota, request count, cost và cleanup trước khi dùng.
4. Chỉ sau khi mọi gate được xác nhận mới chuẩn bị packet live mới; không coi kế hoạch R15 hoặc preflight R14 là approval.

## Hướng dẫn code

### 1. Chặn thiếu report và provenance mismatch

- Runner/reducer phải fail-closed khi report được yêu cầu nhưng file không tồn tại, fingerprint không khớp, artifact SHA không khớp binary thực chạy, hoặc report thiếu trường bắt buộc.
- Trạng thái cần phân biệt: `REPORT_MISSING`, `NOT_RUN`, `NOT_VERIFIED`, `BLOCKED` và `PASS`; không map file missing thành PASS hoặc `requests=0` thành live success.
- Diagnostic chỉ ghi path tương đối, gate name, checksum và remediation; không ghi secret, raw header, prompt, source, transcript hoặc payload.
- Khi tạo report R15 bổ sung, giữ rõ đó là retrospective correction; không overwrite lịch sử và không gắn evidence phát sinh sau đó vào attempt cũ.

### 2. Kiểm tra evidence packet

Mọi evidence được owner cung cấp phải được đối chiếu với:

- binary SHA và source inventory SHA của binary thực chạy;
- packet fingerprint mới, operator identity/approval, expiry và max cost;
- gateway/model, Anthropic Messages `POST /v1/messages`, API version và auth mode đã redacted;
- upstream hard-quota reference có scope, đơn vị, giới hạn và expiry;
- fixture/project/schema/root disposable, invocation/session/entry correlation và cleanup;
- request count, token/cost evidence và terminal outcome của từng scenario.

Evidence thiếu bất kỳ binding nào phải giữ `NOT VERIFIED`. Không dùng log count, TCP EOF, child exit, local budget marker hoặc test transport thay cho trusted provider/quota evidence.

### 3. Giữ nguyên contract native

- Không thêm Anthropic/Codex `/v1/responses` vào N6; nếu gateway chỉ có Responses, dừng `BLOCKED: protocol mismatch`.
- Không fallback ACP, không retry/redirect/provider probe và không bật test hold seam trong production binary.
- Giữ các caps đã duyệt: tối đa 4 HTTP requests/scenario và 16 toàn run, 4096 output tokens/request, 15 giây request/turn, 5 giây cleanup/owner, 30 giây child wall; một continuation vẫn tính vào request cap.
- Giữ revoke-before-drain, invocation-specific receipt, `Unconfirmed` khi thiếu trusted termination/admission evidence và cleanup ownership.

### 4. Nếu owner xác nhận R15 chưa chạy

- Tạo report R15 với bảng A/B/C-SSE/C-RPC: `NOT RUN`, requests `0`, provider `NOT CONTACTED`, quota/billing `NOT VERIFIED`, lý do và blocker owner.
- Chạy targeted tests cho missing-report/schema validation, packet rehash, fail-closed approval/quota/protocol gates và cleanup reducer.
- Không gọi provider chỉ để lấp report thiếu.

### 5. Nếu owner cung cấp R15 live evidence hợp lệ

- Rehash artifact và source inventory từ disk trước khi đọc verdict.
- Revalidate exact approval và expiry; approval không bind đúng packet thì dừng.
- Đối chiếu từng ca A, B, C-SSE, C-RPC độc lập; race, missing receipt, cost unknown hoặc cleanup failure giữ `NOT VERIFIED`/`Unconfirmed`.
- Nếu artifact/config/fixture thay đổi, tạo packet mới và không reuse approval cũ.

## Owner cần hỗ trợ

Báo owner ngay nếu cần một trong các việc sau:

- khôi phục hoặc xác nhận report R15 chính thức;
- cung cấp provenance/attestation cho binary và source inventory;
- xác nhận gateway/model và `/v1/messages`;
- cung cấp upstream hard-quota/billing evidence có scope;
- cấp exact consent live gắn packet mới;
- cấp runtime access cho fixture disposable, process-group hoặc IPC.

Thông báo phải nêu gate/file/symbol, evidence đã kiểm, diagnostic redacted, quyết định cần owner và targeted check để xác nhận. Không xin hoặc ghi credential trong chat/report.

## Validation và tiêu chí kết thúc

Chỉ chạy validation hẹp cho report schema, provenance, packet, quota/protocol gate và reducer; thêm `cargo check --bin forgerust`, `cargo fmt --all --check`, `git diff --check` khi có code thay đổi. Không full suite, Remote CI, provider live, commit hoặc push mặc định.

R16 chỉ hoàn thành khi một trong hai trạng thái được ghi rõ:

1. R15 report được khôi phục và mọi evidence được xác minh; hoặc
2. R15 được ghi nhận chính thức là chưa chạy/không đủ evidence, N6 giữ `PARTIAL`, và owner nhận blocker cụ thể.

File này là hướng dẫn triển khai, không phải live consent hay báo cáo nghiệm thu.
