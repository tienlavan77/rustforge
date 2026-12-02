# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R8

Ngày: 2026-12-01
Project vận hành: 10 — ForgeRust
Kết quả: PARTIAL

## Thay đổi đã thực hiện

Đã sửa src/modules/code_index/index_repository.rs để bounded retry bao quanh đúng transaction file projection:
- chỉ retry MariaDB 1205 và 1213;
- backoff 100ms, 250ms, 500ms kèm jitter;
- transaction lỗi được rollback và connection được trả trước khi sleep;
- lỗi parser, foreign key, invalid source và lỗi permanent không retry;
- retry không tạo thêm file projection ngoài transaction thành công.

Đã sửa Rust parser để trait implementation giữ đầy đủ trait path trong symbol_key, tránh duplicate key phát hiện ở R7.

## Validation code

cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --all-targets --no-fail-fast: PASS

Full suite: 32 unit tests PASS; API/auth/config/file service/project API/worker watcher PASS; graph_reconciliation 2 passed, 1 ignored; projects_api 4 passed; worker_watcher 1 passed; 0 failed.

## Project 10 smoke test

Đã chạy command chính thức: target/debug/forgerust project index rebuild --project-id 10.
Rebuild hoàn tất, 143 files queued, return code 0.

Đã activate worker bằng project activate --project-id 10. Worker xử lý queue và reconciliation. Sau đó deactivate graceful.

Trạng thái sau shutdown: project 10 stopped, worker stopped/process_id NULL, server vẫn chạy.

Dữ liệu sau R8 rebuild: index_version 23, graph_version 2, metadata ready, reconciliation completed 2, reconciliation failed 0, index completed 4222, skipped 32351.

Trong 10 phút sau lần rebuild R8, failed index jobs mới = 0 và failed reconciliation jobs mới = 0. Ba failed jobs cũ được giữ nguyên để audit.

## Facts và API

Facts: files 143, symbols 666, scopes 189, bindings 490, imports 487, calls 5648, references 1487, dependencies 0, tests 41.

Graph API project 10 gồm index status/files/symbols, callers/callees/references/dependencies/tests/impact/trace đều trả HTTP 200 với Admin JWT. Không token trả 401; health public trả 200. Index status trả project_id 10, files 143, symbols 666, graph_version 2.

## Các gate R8 chưa đạt

Chưa có deterministic Rust fixture độc lập chứng minh typed receiver method, alias import, qualified call, ambiguous candidate và dynamic dispatch.

Resolution trên project 10 còn thấp: calls stale 1/unresolved 5647, imports unresolved 487, references unresolved 1487, dependencies 0.

Chưa có fixture độc lập chứng minh candidate list nhiều target, dependency projection và trace limits max_depth/max_nodes/max_edges/max_files/timeout.

## Source safety

Không có source file project 10 bị worker chỉnh sửa. Chỉ có thay đổi code có chủ đích trong src/modules/code_index/index_repository.rs và src/modules/code_index/parsers/rust.rs.

## Bảng kết quả

| Nhóm | Kết quả |
|---|---|
| File retry 1205/1213 | PARTIAL — implementation và smoke pass; chưa có injected file-worker test riêng |
| Failed jobs mới | PASS |
| Rust exact fixture | PENDING |
| Ambiguous candidate | PENDING |
| Dependency candidate | PENDING |
| Trace limits | PENDING |
| Project 10 rebuild | PASS |
| Reconciliation/version | PASS |
| Worker scope/shutdown | PASS |
| Source safety | PASS |
| Full validation | PASS |

## Kết luận

R8 đạt reliability và operational smoke trên project 10: bounded retry đã thêm, rebuild thật thành công, worker thật xử lý queue, reconciliation publish graph version mới, API đúng scope và shutdown an toàn.

R8 vẫn là PARTIAL vì các gate semantic bắt buộc chưa có deterministic fixture: exact Rust import/call/method, ambiguous candidate, dependency projection và trace limits. Cần tạo fixture nhỏ độc lập và bổ sung test retry file worker 1205/1213 trước khi gọi R8 PASS.
