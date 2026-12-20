# Phase N4 — Revision 4 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N4/revision-4.md`.
Plan SHA-256: `d9518601fa3070708fb434bcda3555fb88f590d519bab7d586cb9ea598cefed7`.

**Trạng thái: N4 PASS local trong phạm vi project-root lookup; sẵn sàng bàn giao N5.**

## Tóm tắt R3

R3 đã triển khai statement deadline native 1.5 giây cho `FileService::root`, dùng MariaDB 11.8.9, receipt theo invocation và cleanup owner. R3 chứng minh query `projects` bị lock có thể kết thúc trong budget; các domain operation khác không được suy diễn là cancellable.

Revision 4 yêu cầu review/hardening, không viết lại cơ chế đã PASS và không mở rộng sang N5 trong cùng patch.

## Kết quả review

Không phát hiện thiếu invariant production cần thêm patch:

- Statement budget chỉ xuất hiện trong task-local native invocation context; ACP/caller thường không có context nên giữ SQL cũ.
- `project_id` tiếp tục là bound parameter.
- Không có `SET GLOBAL`, `KILL QUERY`, processlist control hoặc quyền MariaDB mới.
- Checkpoint trước/sau query và receipt sau dispatcher completion vẫn giữ nguyên.
- `close()` giữ uncertainty khi reply sai ID/framing lỗi hoặc thiếu completion evidence; cleanup idempotent không biến Unconfirmed thành Closed.
- Revoke stage/review/commit xảy ra trước drain; overlay publication dùng gate cancel-vs-mutate.
- Connection/pool không bị tái sử dụng qua một connection ID thủ công; statement deadline dùng `SET STATEMENT` theo câu lệnh, không lưu session setting.
- Lỗi DB không đưa SQL, lock detail, connection ID hoặc credential vào model output/log.

Vì review không tìm thấy lỗi cụ thể, em không thêm abstraction hoặc đổi tên chỉ để tạo diff. Các thay đổi production của R3 được giữ nguyên.

## Targeted validation

Chỉ chạy phần bị ảnh hưởng, không chạy full suite:

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --lib native_n4r2_ -- --test-threads=1` | 4 passed / 0 failed / 0 ignored |
| `cargo test --lib native_n4_cancel_inflight_mcp_cleanup -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo check --lib` | PASS |
| `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

MariaDB: `11.8.9-MariaDB-4ubuntu2`.

Test lock production tiếp tục chứng minh: giữ lock `projects`, quan sát query root chờ lock, cancel, statement deadline trả trong budget, receipt đúng invocation và cleanup owner hoàn tất. Nhánh không có completion evidence vẫn fail-closed thành Unconfirmed. Schema disposable/root được cleanup; không còn native fixture schema sót lại.

Full suite, live Anthropic, Remote CI, commit/push: NOT RUN theo yêu cầu.

## Bàn giao N5

N4 đã đóng gate local trong phạm vi project-root lookup với statement deadline và receipt cleanup. N5 tiếp theo là native CLI routing:

- backend `native-anthropic` riêng;
- không đổi route ACP `claude`/ `codex`;
- không fallback giữa native và ACP;
- fail closed khi thiếu key/model/endpoint không hợp lệ;
- bind project/session qua `BoundMcpSession` và native orchestrator;
- chỉ dùng MCP logical server `forgerust`;
- staged edit vẫn overlay và host-approval-only.

Không claim live Anthropic hoặc cancellation cho mọi domain operation.

## Checksums source

- `src/modules/mcp/native_operation.rs`: `7c6eeed5a271db12b6c5fe2c51ac5d4cfcb6bf1d7fbdbbe15fb65d7521744fdc`
- `src/modules/files/service.rs`: `e07eee6698fecbd2cb67b9a92fa59d909ffbdee2011f253fea54e69028ecd7e4`
- `src/modules/mcp/agent_session.rs`: `62075902aef5ce54087f93534d582348a702856dae48f0aad411464aedf5dff0`
- `src/modules/mcp/agent_session/native.rs`: `da14e21de55af1f336b530127b296e15be175988850be9efc691f3cd6621046b`
- `src/modules/tools/edit_overlay.rs`: `b206536694794bf4c6bd1d9cad6bf8ad95a4d3dd5c3ed0139a8356693d157515`

Đã dùng code_search -> code_read checksum cho statement budget/native connector; impl method đọc qua FileService file_read. Không commit/push.
