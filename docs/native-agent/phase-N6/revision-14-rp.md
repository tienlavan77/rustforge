Giữ một attempt/scenario, tối đa 4 HTTP requests/scenario và 16 toàn run; 4096 output tokens/request, 15s request/turn, 5s cleanup/owner, 30s child wall. Không retry/fallback/redirect/provider probe hoặc bật hold seam production.

**Chưa đủ nghiệm thu R14/N6.** Mã runner không thay đổi trong lượt này; đã chuẩn bị inventory hiện hành và chạy targeted validation. Phần còn lại là gỡ runtime authentication, xác nhận quota/protocol và exact operator approval để chạy bốn ca live thật. Báo cáo này không phải consent live.

## Bổ sung điều tra chữ ký JWT

Tóm tắt trước bổ sung: R14 PARTIAL, preflight dừng tại principal; trước đây chưa phân biệt token hết hạn, chữ ký hay role. Operator xác nhận vừa đăng nhập lại nên đã chẩn đoán trực tiếp qua host FileService và Settings::from_env mà không xuất secret.

Chẩn đoán local dùng jsonwebtoken decode với HS256, issuer/audience từ đúng Settings của CLI, leeway=0. Kết quả: JWT_VALIDATION=InvalidSignature. Đây là chữ ký không hợp lệ dưới secret CLI hiện hành; không phải kết luận hết hạn hoặc thiếu Admin. Chưa tới truy vấn user/role. Nguyên nhân gốc có thể secret server/CLI khác nhau hoặc token bị sửa khi lưu; chưa đủ bằng chứng phân biệt hai trường hợp.

Thử HTTP Admin trên localhost:3300 không kết nối được (status 0); server process quan sát trước đó đã dừng/đổi PID, nên chưa so sánh token với server đang phát hành. Không gọi provider.

cargo test --lib diagnose_native_operator_runtime -- --nocapture --test-threads=1: 1 passed, 0 failed, 0 ignored; đây là diagnostic thực chạy, không phải authentication PASS. Đoạn diagnostic tạm đã được gỡ sau chạy; không thêm secret-dependent test vào suite. Giữ nguyên guard xác thực. Bước tiếp theo là đối chiếu nguồn FORGERUST_CONFIG_FILE và AUTH_JWT_SECRET/FORGERUST_AUTH_JWT_SECRET giữa terminal HTTP server và CLI, chỉ so sánh giá trị trong bộ nhớ, không in secret.


## Bổ sung: xác nhận cấu hình root .env

Tóm tắt trước bổ sung: R14 vẫn PARTIAL, preflight principal fail; diagnostic trước xác định chữ ký không hợp lệ nhưng chưa biết secret root có khớp CLI hay không.

Diagnostic tạm đọc đúng root .env qua FileService, với FORGERUST_CONFIG_FILE trỏ cùng file:

- RUNTIME_SECRET_MATCHES_ROOT=true.
- Token có 3 segment, không có prefix Bearer và không có whitespace.
- ROOT_JWT_VALIDATION=InvalidSignature.
- PRINCIPAL_STATUS=401.
- Không truy vấn provider; không in token/secret.

Kết luận: CLI và root .env dùng cùng secret, nhưng token hiện tại không được ký bằng secret đó. Khả năng còn lại là server đã phát hành token trước khi .env đổi hoặc server đang chạy với environment/secret cũ. Cần restart HTTP server sau khi .env ổn định, đăng nhập lại qua /api/auth/login, rồi chạy preflight. Không cần sửa auth bypass. Diagnostic tạm đã được gỡ sau khi chạy.

Targeted diagnostic: cargo test --lib diagnose_native_root_runtime -- --nocapture --test-threads=1 — 1 passed, 0 failed, 0 ignored; đây là bằng chứng chẩn đoán, không phải authentication PASS. git diff --check PASS.


## Bổ sung: token mới và preflight root config PASS

Tóm tắt trước cập nhật: báo cáo giữ R14/N6 PARTIAL và ghi lỗi InvalidSignature khi kiểm root config; chưa có bằng chứng authentication thành công cho token mới. Operator nay xác nhận đã đăng nhập và cập nhật token vào root .env.

Đã chạy lại production CLI không --live, cả FORGERUST_CONFIG_FILE và --provider-config đều trỏ /home/data/sites/rust-programs/forgerust/.env. Không đọc/in credential trong chat/report.

- Exit 0; operator Admin ID 43 xác thực thành công.
- Run: 083a64d6-7878-4487-b414-43c78b815b81.
- Fingerprint: sha256:4266076cfefb847811145621ffa267101fcca530f7cd0393d9128888c5bf3e3b.
- Binary SHA: sha256:2fe27b5564a9ff1870f7855733b32b73723cba92828e92f1606683444275aa52.
- Source inventory SHA: sha256:a25c01d9b4fd71f90fb523f84f34f7eea23c354c1047ee2ac205e3a2336ed943.
- preflight=true; ReadOnly/Staged production child thành công; cleanup=true.
- Fixture schema riêng: forgerust_mcp_test_a9900c4288bd4cdab854599360ff8073; runner xác nhận cleanup trước trả report.
- live=false. A/B/C-SSE/C-RPC NOT RUN, requests=0 từng ca, không gọi provider.
- Budget đã duyệt 1 USD (1,000,000 microUSD); reference preflight-only-quota-unverified không phải hard-quota upstream đã xác minh.

Blocker authentication đã được gỡ trong lần chạy này. Không khẳng định nguyên nhân InvalidSignature lịch sử là duy nhất do server restart: lần này chứng minh token/config hiện hành tương thích. R14/N6 vẫn PARTIAL, còn upstream quota/protocol confirmation và exact packet consent trước bốn ca live. Không reuse fingerprint dry-run làm approval live. Không sửa code hoặc chạy lại full-suite trong lượt này.


## Bổ sung: live run sau operator approval — 2026-12-13

Tóm tắt trước cập nhật: preflight root config đã PASS với Admin ID 43; R14 còn chờ approval live. Operator đã nhập đúng packet approval:

`APPROVE sha256:66ee8b0f36e1075e0e23b23ca4316f3e13021c8545a78c851dea5285dc64ba74 1000000`

Runner đã chấp nhận approval và dispatch provider thật đúng endpoint/model trong packet. Kết quả run live:

- Run: `4256b330-99f8-4574-92f2-534c1b9933ff`.
- Fingerprint: `sha256:66ee8b0f36e1075e0e23b23ca4316f3e13021c8545a78c851dea5285dc64ba74`.
- A: `NOT VERIFIED: provider/scenario/evidence failure`; run `5a438c91-3aa1-4f9a-a2e4-c36a2506fd0a`, session `9be6b7a9-94e3-4da5-a2da-a6267b2beca0`, plan SHA `sha256:bae5dab71a9f5f4d36b8993bb619cdb5651219cc517f9ca56ac155bee94239c5`, request count `null`.
- B/C-SSE/C-RPC: NOT RUN vì runner dừng sau case A theo one-attempt/no-retry policy.
- cleanup=true; fixture/process/session cleanup hoàn tất.
- Cost/billing: NOT VERIFIED. Không suy request null hoặc cost chưa biết thành zero.

Đây là provider live evidence thật cho việc A không đạt verifier/completion contract, không phải PASS. Raw provider error, headers, payload, prompt, source và transcript không được ghi vào report. Không retry dưới cùng approval/fingerprint; nếu sửa theo evidence cần packet và consent mới.

R14/N6 vẫn PARTIAL: authentication/preflight và consent đã PASS, nhưng A NOT VERIFIED và B/C chưa chạy; hard-quota/billing vẫn chưa có evidence độc lập.