# Phase N6 — Revision 3: Hướng dẫn code cho harness nghiệm thu

Đầu vào: [`revision-2-rp.md`](revision-2-rp.md) và tiêu chí A/B/C trong [`revision-2.md`](revision-2.md). R2 có 8 test mục tiêu PASS offline, đã build binary workspace và thêm observer opt-in. R2 gửi **0** request live; smoke R1 không phải bằng chứng cho artifact R2. **N6 vẫn PARTIAL.**

## 1. Phạm vi và điều kiện dừng

- Chuẩn bị harness offline trước; **không gọi provider live** nếu operator chưa phê duyệt riêng gateway, model, fixture tổng hợp, nội dung tool gửi ra, số request tối đa từng ca, giới hạn token/timeout và ngân sách. Cấu hình có sẵn, consent smoke R1 và việc yêu cầu viết code không thay cho consent A/B/C. Không có consent thì chỉ ghi `BLOCKED` cho live.
- Transport mục tiêu vẫn là `native-anthropic` → HTTPS `/v1/messages` theo `anthropic-messages`; giữ `x-api-key`, `anthropic-version`, validation endpoint/model và policy không redirect/proxy ngầm/retry. Gateway chỉ hỗ trợ `/v1/responses` thì ghi `BLOCKED: protocol mismatch`; OpenAI/Codex Responses là workstream khác. Không sửa hai route ACP cũ, không fallback, không thêm quyền hoặc tool, không expose `edit_commit`.
- Chỉ sửa Rust khi harness không thể lấy bằng chứng chuẩn từ đường production. Không mở rộng observer thành API telemetry công khai hoặc bật mặc định. Không làm lại decoder, agent loop, statement deadline N4 hay cơ chế commit.

## 2. Bắt đầu từ code đang có

Dùng `code_search` → `code_read` với checksum và `include_related` để lần ranh giới, không lấy tên event làm bằng chứng hành vi. Các điểm vào đã ghi trong R2: `src/modules/agent/observer.rs`, `orchestrator.rs`, `bridge.rs`, `src/cli/commands/agent_native.rs`, `src/modules/agent/anthropic/tests/n5.rs` và `tests/agent_native_cli.rs`. Tìm tiếp server admission/revoke và FileService overlay/disk path bằng công cụ index. Sau patch, đọc lại symbol/test với checksum mới. Nếu phải fallback, ghi giới hạn. Thêm summary file và comment function/test song ngữ cho code mới hoặc sửa.

## 3. Triển khai harness offline trước

1. **Fixture và artifact.** Tái dùng mô hình MariaDB/project disposable ở loopback R2; actor có quyền tối thiểu, không dùng project 10 hoặc đăng ký actor vào DB ứng dụng. Seed file tổng hợp qua đường fixture hợp lệ, index production và đợi checksum hiện hành. Ghi expected symbol, range, nội dung/SHA trước và sau. Harness chạy binary `./target/debug/forgerust` đã build từ workspace; ghi HEAD, dirty source manifest và SHA-256 binary. Chỉ dọn schema/root/process do harness tạo, sau khi owner đã kết thúc.
2. **Collector.** Đọc stdout và stderr đồng thời với giới hạn thời gian và bộ nhớ. Chỉ parse dòng `native_observer {json}` từ stderr; stdout không xác nhận dispatch. Fail evidence khi malformed/overflow/writer failure, sequence sai, event cần thiết thiếu hoặc CLI báo `native_observation_incomplete`. Không ghi raw prompt/transcript/tool args/results/header/secret. Phân biệt request attempt trước `provider.open` với request đã thực sự gửi; chỉ dùng số đếm ở ranh giới transport có thể kiểm chứng, hoặc ghi không quan sát được.
3. **Bổ sung đúng điểm thiếu evidence.** `bridge_call_authorized` là pre-call, không phải server admission. Khi cần chứng minh admission/revoke, lấy metadata từ gate/dispatcher server và đối chiếu lifecycle thực. Ghép invocation/result/continuation bằng sequence hoặc ID cục bộ không lộ raw ID; chỉ kết luận wire correlation sau guard so khớp thực. Đối chiếu range và checksum tại FileService, overlay readback trong session và snapshot disk độc lập qua đường host, không đọc nhầm overlay làm disk. Chỉ thêm event hữu hạn nếu cơ chế có sẵn không đủ; event không tham gia cấp quyền hay thay thế receipt. Nếu không chứng minh được một tiêu chí thì để thiếu evidence, không bỏ tiêu chí.
4. **Cancel harness.** Chạy CLI con riêng và gửi SIGINT tới đúng PID do harness sở hữu. Chỉ dùng PTY nếu cần chứng minh Ctrl-C từ terminal; nếu dùng SIGINT trực tiếp thì ghi đúng đó là kiểm tra signal, không claim tương tác terminal. Trigger từ delta thật runtime, không `sleep`; loopback giữ stream ở trạng thái pending để kiểm tra thứ tự quyết định. Phải phân biệt signal đã gửi, runtime nhận cancel, và terminal đã thắng trước cancel. Không thêm latch để giữ provider trong bản production. Await child, session và pool trong deadline; nếu owner không tự kết thúc thì ghi lỗi và chỉ dọn tài nguyên của harness, không nâng thành `Closed`.
5. **Kiểm thử offline.** Dùng HTTP/SSE loopback và dispatcher production trên fixture disposable để kiểm tra collector bằng dấu hiệu thật, và tối thiểu một nhánh chứng cứ thiếu hoặc delta/terminal race không được tính PASS. Không thêm nhánh dùng credential thật mặc định trong `cargo test`.

## 4. Khi operator duyệt: chạy từng ca live một lần

| Ca | Cách chạy trên fixture đã duyệt | Điều kiện PASS |
| --- | --- | --- |
| A — đọc | Profile chỉ đọc: `code_search` → `code_read` theo SHA → `file_read` theo range. | Dispatch đúng project, symbol hiện hành, đúng range và kết quả khớp `tool_use_id` trong continuation; lời giải thích khớp fixture, terminal và cleanup đều hợp lệ. |
| B — stage | Profile staged: stage một chỉnh sửa nhỏ rồi đọc lại cùng path trong session. Host không duyệt commit. | Readback chứng minh nguồn overlay và SHA đúng; disk snapshot trước/sau không đổi; không có commit/publication; overlay bị discard/revoke. |
| C — hủy | Nhận runtime delta, xác nhận turn còn active, gửi Ctrl-C/SIGINT; không tạo truy vấn DB khóa chỉ để chạy ca này. | Delta → signal → runtime cancel trước terminal; revoke trước drain, không admission mới sau revoke; cleanup đúng deadline và disk không đổi. Nếu có invocation in-flight, phải có receipt đúng invocation hoặc bằng chứng ngăn admission theo N4; không đủ bằng chứng thì `Unconfirmed`, không PASS. |

Không tự retry khi model không đi đúng luồng hoặc terminal thắng trước cancel; báo kết quả theo ca. Không chạy lại smoke như một ca thay thế. Đếm request thật nếu quan sát được; ghi `NOT OBSERVED` cho usage/chi phí không đo được, không suy ra từ token cap hoặc stdout.

## 5. Validation hẹp và báo cáo

- Chỉ chạy test mới của harness và filter gần điểm sửa: observer → `cargo test --lib native_n6_observer -- --test-threads=1`; bridge/continuation → `cargo test --lib native_n5_cli_dispatch_integrated -- --test-threads=1`; signal/cleanup → test SIGINT mới và `native_n5_terminal_cleanup` nếu chạm lifecycle. Nếu chạm CLI routing/config mới chạy `cargo test --test agent_native_cli -- --test-threads=1`. Xác minh tên test trước khi chạy, chọn theo diff thay vì chạy cả danh sách. Không chạy lại DB-lock matrix nếu không chạm receipt/statement deadline.
- Khi sửa Rust: `cargo check --bin forgerust`, `cargo fmt --all`, `cargo fmt --all --check` và `git diff --check`; tái dùng Cargo cache/incremental. Không chạy full suite, Remote CI, cài lại CLI, commit hoặc push.
- Tạo `revision-3-rp.md`: phạm vi và consent (đã lược thông tin nhạy cảm), source/binary identity, số test pass/fail/ignored, kết quả từng ca và cleanup fixture. Tách rõ `PASS offline`, `NOT RUN/BLOCKED live` và `PASS live`; chỉ kết luận **N6 PASS** khi đủ A/B/C trên artifact và gateway đích đã được duyệt.
