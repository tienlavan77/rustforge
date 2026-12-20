# Phase N4 — Revision 3 Report

Ngày: 2026-12-12.
Plan: docs/native-agent/phase-N4/revision-3.md.
Plan SHA-256: d9518601fa3070708fb434bcda3555fb88f590d519bab7d586cb9ea598cefed7.

Trạng thái: PASS local cho native FileService::root với statement deadline MariaDB và receipt cleanup; các domain operation khác ngoài scope vẫn chưa được claim.

## Tóm tắt báo cáo trước

Đã đọc revision-2-rp.md. R2 đã có reply buffer bền qua cancel, receipt theo invocation, revoke authority trước drain, checkpoint FileService và gate publication chống cancel-vs-mutate. R2 còn PARTIAL vì query projects bị khóa quá deadline có thể chưa có receipt tại thời điểm báo cáo.

R3 chỉ xử lý native FileService::root, không sửa orchestrator, ACP, catalog hay host approval.

## Thay đổi

- Thêm statement budget cố định 1.5 giây trong native context.
- FileService::root dùng SET STATEMENT max_statement_time=1.5 FOR SELECT root_path FROM projects WHERE id=? LIMIT 1.
- project_id vẫn là bound parameter; không dùng SET GLOBAL, không đổi session setting trong pool, không KILL QUERY và không mở rộng quyền DB.
- Caller ACP/thông thường không có native context nên vẫn dùng câu SQL cũ.
- Checkpoint chạy trước/sau lookup; receipt chỉ phát sau khi dispatcher future kết thúc.
- Revoke stage/review/commit trước drain; reply sai ID/framing lỗi vẫn giữ uncertainty.

## MariaDB và test

MariaDB thực tế: 11.8.9-MariaDB-4ubuntu2.

Targeted evidence:

- native_n4r2_ group: 4 passed, 0 failed, 0 ignored.
- native_n4_cancel_inflight_mcp_cleanup: 1 passed, 0 failed, 0 ignored.
- native_n4_multiround_staged_runtime: 1 passed.
- agent_overlay_quota_matrix: 1 passed.
- agent_staged_edits_require_host_snapshot_approval: 1 passed.
- cargo check --lib: PASS.
- cargo fmt --all, fmt check và git diff --check: PASS.

Test DB khóa projects, quan sát query production chờ lock rồi mới cancel. Với statement timeout MariaDB, query được DB trả trong budget; receipt đúng invocation và cleanup owner hoàn tất. Tool sau, continuation, replay và commit đều không chạy.

Nhánh không có completion evidence vẫn giữ Cancelled + Unconfirmed. Không chạy full suite theo yêu cầu; không gọi API thật, Remote CI, commit/push.

## Giới hạn

R3 chứng minh một operation production cụ thể: project-root lookup trên MariaDB 11.8.9. Không suy diễn mọi query, parser, filesystem I/O hoặc worker đều cooperative-cancellable.

Gate query lock có statement timeout và receipt: PASS local.
Gate query lock không có completion evidence: vẫn PARTIAL, fail-closed.
Gate hủy mọi domain operation: out of scope, không claim.

## Source checksum

native_operation.rs: 7c6eeed5a271db12b6c5fe2c51ac5d4cfcb6bf1d7fbdbbe15fb65d7521744fdc
files/service.rs: e07eee6698fecbd2cb67b9a92fa59d909ffbdee2011f253fea54e69028ecd7e4
agent_session.rs: 62075902aef5ce54087f93534d582348a702856dae48f0aad411464aedf5dff0
agent_session/native.rs: da14e21de55af1f336b530127b296e15be175988850be9efc691f3cd6621046b
agent/anthropic/tests/n4.rs: 7f9f12c9777c2ac4b0c1482a39e7fa0ab4c774483ea83a6c45654e1fb8c3be43
revision-3 plan: d9518601fa3070708fbf19f40675979ae5b284e3520aee8ac304b715a8cc756