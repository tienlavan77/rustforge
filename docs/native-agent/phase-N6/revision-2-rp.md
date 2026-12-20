# Phase N6 — Revision 2 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N6/revision-2.md`.
Plan SHA-256: `41678bc34bc31e3f7012c5be5ddfcfdd2300dbb69ccc47498ebfa10b8bce5959`.

**Trạng thái: observer preparation PASS offline; N6 vẫn PARTIAL, live A/B/C NOT RUN.**

## Tóm tắt báo cáo trước

R1 bổ sung cấu hình provider qua file env đọc bằng FileService; 7 test offline PASS. Một smoke trước R2 dùng project 10, trả OK và exit 0 qua gateway Anthropic Messages. Smoke không chứng minh A/B/C, không xác định backend nội bộ của gateway, không được chuyển PASS sang artifact mới.

R2 yêu cầu giữ transport/quyền, dùng fixture disposable và thu evidence runtime nếu thực hiện live. Sau khi nhận câu hỏi về phạm vi/chi phí ba ca, operator trả lời “khong can dau!”. Đã thông báo cách hiểu là không cần chạy live lúc này và tiếp tục hoàn tất phần code/test offline. Không coi câu trả lời đó là phê duyệt ngân sách hoặc cho phép gửi dữ liệu A/B/C.

## Code đã triển khai

Thêm observer metadata opt-in bằng `FORGERUST_NATIVE_OBSERVER=1`, mặc định tắt; chỉ native CLI sử dụng. Output người dùng giữ trên stdout, metadata theo dòng `native_observer {json}` trên stderr.

Observer dùng task-local channel bounded, không spawn task reader độc lập, không giữ hoặc log credential/model/URL/prompt/source/tool arguments/results/transcript/raw IDs. Payload event là enum hữu hạn, số thứ tự cục bộ, tên tool compile từ catalog và boolean thành công.

Các vị trí quan sát:

- Request: trước khi poll provider.open; đây là **attempt**, không chứng minh HTTP đã được gửi.
- Text delta: sau khi event được native state machine chấp nhận; không đếm chunk stdout.
- `bridge_call_authorized`: sau DB authorization và connection readiness check, trước native MCP call.
- `bridge_result_correlated`: sau khi native ticket/result được state machine chấp nhận.
- `continuation_validated`: sau khi dựng continuation qua validator hiện có.
- `end_turn_validated`: sau terminal completion/projection guard.
- `cancel_signal`: khi interrupt future được CLI nhận ở các nhánh chờ runtime/output.
- `session_closed`/`session_unconfirmed`: từ kết quả cleanup thật, không suy từ TCP EOF.
- `pool_closed`/`pool_unconfirmed`: sau shutdown pool thực tế.
- `turn_failed`: outcome runtime không Completed; không chứa lỗi provider thô.

Giới hạn 512 event; try_send không block dispatch. Overflow hoặc lỗi writer/timeout writer 1 giây đánh dấu evidence incomplete. Nếu turn thành công nhưng observer incomplete, CLI trả `native_observation_incomplete`; lỗi chính của turn/cleanup vẫn được giữ khi đã thất bại. Không thêm quyền, tool, retry, fallback, auto-commit hoặc nới deadline provider/tool.

## Giới hạn evidence phải giữ rõ

Observer hiện là **seam chuẩn bị**, chưa phải acceptance harness đầy đủ:

- Bridge authorization event **không phải** trusted event sau admission ở dispatcher server; không tự claim no-new-admission-after-revoke từ event này.
- Result/continuation event xác nhận các guard runtime hiện có đã đi qua, nhưng chỉ ghi metadata tổng quát; không export mapping ID để kết luận mọi ID live đúng chỉ từ event count.
- Chưa thêm event xác nhận readback overlay ở FileService, range/SHA hoặc host disk snapshot riêng. Các đối chiếu đó có trong test loopback disposable; chưa phải live evidence.
- Observer không khóa provider ở trạng thái active sau delta. Khi làm ca C phải kiểm tra thứ tự delta → signal → cancel và loại trường hợp terminal đã thắng; không suy C PASS chỉ vì thấy text.
- Chưa có harness PTY/SIGINT cho live A/B/C hoặc cleanup receipt matrix mới. Không claim observation preparation đã đóng những gate đó.

Không thay wire endpoint/auth/decoder, không thêm OpenAI Responses. N6 vẫn dùng Anthropic Messages qua gateway; first-party Anthropic và backend gateway không được xác nhận bởi R2.

## File thay đổi

| File | Nội dung |
| --- | --- |
| `src/modules/agent/observer.rs` | Module mới: bounded task-local metadata, async stderr sink, redaction/overflow/writer-failure test |
| `src/modules/agent/mod.rs` | Đăng ký observer nội bộ |
| `src/modules/agent/orchestrator.rs` | Event request attempt, delta, terminal và continuation tại guard runtime |
| `src/modules/agent/bridge.rs` | Event authorization trước call và ticket-correlated result |
| `src/cli/commands/agent_native.rs` | Bật observer opt-in, signal/session/pool outcome metadata; không đổi route ACP |
| `src/modules/agent/anthropic/tests/n5.rs` | Loopback production MCP quan sát order/redaction, giữ assert tool IDs/range/overlay/disk |
| `tests/agent_native_cli.rs` | Cô lập env observer; test preflight lỗi không phát cleanup success giả |
| `docs/native-agent/phase-N6/revision-2-source-manifest.json` | Manifest checksum source dirty/untracked và identity artifact |
| `docs/native-agent/phase-N6/revision-2-rp.md` | Báo cáo này |

Đọc skill/quy ước ForgeRust đã áp dụng trong session; điều hướng bằng code_search → code_read SHA và FileService. Re-check observer/orchestrator/CLI symbols sau index cập nhật. Các method chưa index riêng đọc qua file_read. Code mới có summary/function comment Anh–Việt. Giữ các thay đổi có sẵn trong workspace.

## Targeted validation

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --test agent_native_cli -- --test-threads=1` | 5 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n6_observer -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n5_cli_dispatch_integrated -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n5_terminal_cleanup -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo check --bin forgerust` | PASS |
| `cargo build --bin forgerust` | PASS |
| `./target/debug/forgerust agent run --help` | PASS offline |
| `cargo fmt --all`, `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

**Tổng: 8 passed / 0 failed / 0 ignored**, không cộng lượt chạy lặp. Không chạy toàn bộ lib/suite. CLI/observer tests chọn theo boundary mới; loopback chứng minh metadata không lộ fixture content và thứ tự call/result/delta/end_turn/close; lifecycle test chọn vì chạm CLI signal/cleanup metadata. Không sửa receipt/statement-deadline N4 nên không chạy lại DB-lock matrix.

Loopback dùng HTTP/SSE giả và production BoundMcpSession trên MariaDB disposable, index qua parser/repository production, assert tool_use_id, file_read range, staging và disk không đổi. Fixture cleanup đã await sau test. Không ghi fixture vào users của database ứng dụng.

## Live gates và tài nguyên

| Gate | Trạng thái R2 | Lý do |
| --- | --- | --- |
| A: code_search → code_read SHA → file_read range | NOT RUN / thiếu live evidence | Operator chưa cần live trong lượt này |
| B: stage → overlay readback → disk checksum | NOT RUN / thiếu live evidence | Không có live fixture hoặc host snapshot |
| C: runtime delta → SIGINT → cancel/receipt/cleanup | NOT RUN / thiếu live evidence | Chưa chạy live harness và chưa có consent scope |
| N6 toàn bộ | PARTIAL | Không thay live gate bằng test fake/offline |

Request provider live gửi **trong R2: 0**. Không lặp smoke R1. Model/endpoint runtime thật không được probe hoặc dump trong R2; giữ cấu hình gateway hiện có, protocol mục tiêu `anthropic-messages`, API version `2023-06-01`, header `x-api-key`. Chưa có model/provider consent cụ thể cho A/B/C.

Usage/cost live: **NOT OBSERVED**, không ghi 0 hoặc suy từ max_tokens. Không tạo project/schema/actor live, không dùng project 10 để nghiệm thu source. Test loopback tạo/dọn fixture sở hữu riêng. Không kill worker hoặc process của project khác.

## Artifact identity

HEAD: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`.
Workspace dirty, có native source untracked và thay đổi từ phase trước; HEAD không phải exact source của artifact.

Binary workspace đã build: `target/debug/forgerust`.
SHA-256: `f19aa8eb7012bbfb5e8a3be271264b81745b407aecfc26965971efe41e8353c9`.

Manifest đi kèm ghi SHA-256 FileService của 42 file source/test/Cargo modified hoặc untracked so với HEAD, gồm các phần native trước đó. Manifest không chứa secret. Chưa có live case gắn với artifact mới, không chuyển kết quả smoke binary R1 sang R2.

Full suite, Remote CI, cài lại CLI, commit/push và live A/B/C: **NOT RUN** theo phạm vi lượt này.

## Hướng dẫn code cho lượt tiếp theo

R2 đã đóng phần observer preparation offline, nhưng chưa đóng live gate. Lượt tiếp theo phải làm theo `revision-3.md`; không đổi endpoint/auth/decoder và không gọi lại smoke R1. Chỉ mở live A/B/C sau khi operator xác nhận rõ gateway/model, fixture tổng hợp, tool data được gửi, timeout/token budget và chi phí tối đa. Nếu chưa có xác nhận đó, chỉ được làm harness/test offline và ghi `BLOCKED`.

Các việc còn lại là: tạo fixture disposable qua production path; index và kiểm tra checksum; tạo harness PTY/SIGINT dùng binary workspace; đối chiếu admission/result/overlay/disk snapshot bằng evidence thật; chạy A, B, C mỗi ca tối đa một lần trong scope được duyệt; await cleanup owner và dọn fixture. Không dùng stdout, event count, loopback fake hoặc smoke `OK` thay cho evidence live. Không tự retry, không kill process/worker ngoài process do harness khởi động, không ghi key/raw payload. Protocol Responses cần adapter và acceptance riêng, không được trộn vào N6.
