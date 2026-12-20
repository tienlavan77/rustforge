# Phase N6 — Revision 14: Nghiệm thu live sau dry-run production

## Trạng thái đầu vào

Theo [bổ sung cuối báo cáo R13](revision-13-rp.md#bổ-sung-dry-run-sau-khi-operator-cấp-jwt--2026-12-13), dry-run bằng credential operator thật đã **PASS**: production preflight `ReadOnly`/`Staged`, cleanup xác nhận, **0 provider requests**. Thiếu JWT không còn là blocker của lần chạy đó. Đây chỉ là bằng chứng preflight; gateway/model mới qua kiểm tra policy local, bốn ca live đều `NOT RUN`, upstream hard quota và billing/cost đều `NOT VERIFIED`. **N6 vẫn `PARTIAL`.**

Binary thực chạy trong dry-run có SHA `sha256:bf1307f9d559aad398510e2ccfe0e5cf47f5dcd76ce0ac63ee1da8aeccb7fd54`. Source inventory SHA `sha256:1837e7a46348d09f429807038a83f9c433b226e4202e201f31f4e19f02201a41` mô tả build cũ. Cặp pin này chỉ ghi lại dry-run; không dùng nó làm bằng chứng provenance cho live. Fingerprint dry-run và mức 1 microUSD/reference `preflight-only-not-provider-quota` không hợp lệ làm consent live.

## 1. Owner cần chốt trước khi gọi provider

- Xác nhận gateway HTTPS và model được phép dùng contract Anthropic Messages `POST /v1/messages`, `anthropic-version: 2023-06-01`, qua tài liệu hoặc cấu hình được owner xác nhận. Không gửi request thăm dò ngoài consent. Nếu gateway chỉ hỗ trợ `/v1/responses`, ghi `BLOCKED: protocol mismatch` và tách adapter ngoài N6; không fallback ACP.
- Cung cấp **hard-quota reference có bằng chứng từ upstream**, áp dụng cho credential/phạm vi run, và ngân sách live tối đa ghi bằng microUSD. Request cap nội bộ hoặc một chuỗi reference không tự chứng minh giới hạn tiền ở provider. Thiếu quota/budget được xác nhận thì không chạy live.
- Duyệt danh sách A/B/C-SSE/C-RPC, nội dung synthetic được phép gửi, model, limits, budget và expiry trên packet mới. Runtime credential không thay consent. Nếu credential hết hạn, owner làm mới qua host config/secret store đã duyệt, không gửi JWT/API key/password qua chat hay report.
- Nếu vướng, báo owner ngay với gate/symbol, diagnostic đã redacted, việc cần owner xác nhận hoặc triển khai, và cách kiểm lại. Không sửa auth hoặc nới quota để vượt gate.

## 2. Chuẩn bị đúng artifact và packet

1. Chốt binary production sẽ chạy và tạo hoặc đối chiếu source inventory với build đó; ghi SHA của binary thực chạy và SHA inventory hiện hành. Pin inventory không phải reproducible-build attestation. Không dùng artifact/test transport `cfg(test)` làm live evidence.
2. Chạy `agent native-acceptance` **không `--live`** với cặp pin cuối để xác minh re-auth, fixture synthetic disposable và binding project/schema/root, signed IPC, hai profile production preflight và cleanup. Nếu artifact/config thay đổi hoặc preflight lỗi thì dừng và xác minh lại; preflight không gọi provider.
3. Tạo packet live mới bind binary/source, policy/operator, exact endpoint/model, synthetic scope, limits, quota/budget và expiry. Một attempt/scenario, tối đa **4 HTTP requests/scenario kể cả tool continuations và 16 toàn run**, 4096 output tokens/request, 15 giây request/turn, 5 giây cleanup/owner, 30 giây child wall, hoặc giới hạn chặt hơn được duyệt và được runner thực thi. Không diễn giải một attempt thành một HTTP request.
4. Trên invocation live, operator xem packet thực tế và nhập đúng `APPROVE <fingerprint> <max_cost_microusd>`. Không tái sử dụng fingerprint dry-run. Runner recheck artifact, policy, operator và fixture trước dispatch; thiếu approval, packet hết hạn hoặc có mismatch thì dừng trước provider.

## 3. Chạy và ghi evidence từng ca

| Ca | Điều kiện bắt buộc |
| --- | --- |
| A — search/read/explain | Correlation tool/result đúng invocation; `code_search`, `code_read` đúng symbol SHA, ranged `file_read` đúng range/checksum/current; verdict của semantic verifier; `end_turn`, child exit thành công và cleanup. |
| B — overlay | Stage và overlay readback đúng scope; không commit/publish; `EntryReceipt` đúng entry/session/owner và xác nhận `Absent` sau discard; snapshot disk độc lập qua FileService không đổi. |
| C-SSE — cancel stream | Real text delta trước khi signal child thuộc runner; revoke trước drain; không `end_turn`; trusted terminal evidence và cleanup. Không suy ra RPC đã kết thúc từ TCP EOF hoặc child exit. |
| C-RPC — cancel invocation | Trusted admission của đúng invocation đang chạy; revoke trước drain; receipt đúng invocation sau khi dispatcher thực sự kết thúc hoặc có bằng chứng không được admit. Bằng chứng không admit không thay cho ca hủy RPC đang chạy. Nếu invocation kết thúc trước signal hoặc thiếu bằng chứng thì giữ `NOT VERIFIED`/`Unconfirmed`; không bật test hold trên production. |

Chạy qua runner được ủy quyền, không gọi child riêng, không retry, redirect hoặc fallback. Await cleanup theo ownership sau mỗi ca; dừng trước ca kế tiếp nếu gate hoặc cleanup thất bại. Báo riêng từng ca, error class, cleanup/reap, request count và upstream cost nếu có trusted evidence. Không biến `request_count=null` hay cost chưa biết thành 0. Không lưu credential, raw headers/payload, prompt, source hoặc transcript.

## 4. Phạm vi sửa và tiêu chí kết thúc

R14 ưu tiên nghiệm thu, không viết lại consent/runner chỉ vì chưa có quota hoặc approval. Nếu phát hiện lỗi thực tế, khoanh boundary, dùng `code_search → code_read` với SHA trước và sau sửa, chạy targeted regression và pin lại artifact/inventory trước khi xin consent mới. Không full suite, Remote CI, install, commit hay push mặc định.

Chỉ nâng N6 khi cả bốn ca có trusted evidence từ provider thật trên binary production đã pin và được consent, có cleanup xác nhận và bằng chứng quota/billing theo tiêu chí live. Nếu chưa đủ, giữ `PARTIAL`, nêu ca nào `NOT RUN` hoặc `NOT VERIFIED` và blocker còn lại. File này là hướng dẫn, không phải approval hoặc báo cáo thực thi.
