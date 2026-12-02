# Báo cáo triển khai Code Index/Code Graph R6

Ngày kiểm tra: 2026-12-01.

R6 đã được triển khai và kiểm tra bằng database MariaDB thật. Các thay đổi tập trung vào tính đúng đắn khi có nhiều worker, bằng chứng semantic, phục hồi queue, API projection và migration an toàn.

## Kết quả đã triển khai

### 1. Compare-and-publish và atomicity

Đã bổ sung khóa revision dùng chung theo project cho mọi transaction ghi facts và graph. Publish kiểm tra đồng thời project_id, index_version, graph_version, job id, attempts và lease token.

Batch cũ bị từ chối bằng StaleSnapshot; graph version không bị lùi. Edge replacement, metadata update và receipt của reconciliation job nằm trong cùng transaction. Lỗi sau khi ghi edge hoặc metadata đều rollback cùng transaction.

Đã thêm test compare_and_publish_old_batch_rejected trong tests/graph_reconciliation.rs. Test chứng minh batch B publish được, batch A publish sau đó bị từ chối, project khác không thể dùng claim của project A, và chạy lại snapshot đã publish không tạo version thừa.

### 2. Queue lease, crash recovery và retry

claim_job hiện khóa revision trước khi claim, chỉ cho một consumer claim một job, tăng attempts, thu hồi lease processing quá 60 giây, chuyển job vượt max_attempts sang failed và supersede pending job cũ trong cùng project.

process_reconciliation_once retry có giới hạn cho MariaDB 1205 và 1213, với backoff 100ms, 250ms, 500ms và jitter. Transaction được rollback trước khi sleep; connection không bị giữ trong thời gian backoff. Lỗi permanent không retry vô hạn.

Test reconciliation_crash_recovery kiểm tra hai consumer tranh claim, lease hết hạn, token cũ bị fencing và terminal failed state. Test migration acceptance kiểm tra retry bằng trigger MariaDB: 4 lần thử, rollback metadata/edge, không giữ connection, sau đó lỗi 1452 chỉ chạy một lần.

### 3. Rust semantic resolver

Resolver không còn lookup symbol bằng tên ngắn trên toàn project. Đã bổ sung cây module từ src/lib.rs/src/main.rs, foo.rs và foo/mod.rs, crate/self/super, import group, alias và binding rõ ràng, nhận diện receiver type đơn giản từ parameter, target method có bằng chứng kiểu, parent_symbol_id, module_path và signature_hash.

Caller được chọn theo function/method range, không chọn bừa symbol cùng tên. Dynamic dispatch, glob import và receiver không đủ type evidence vẫn trả unresolved hoặc ambiguous.

Tree-sitter import extraction chỉ nhận import source literal và require("literal"); require(dynamic(...)) không bị ghi thành dependency giả.

### 4. Ambiguous candidates và evidence

Đã thêm bảng code_index_edge_candidates. Edge ambiguous giữ target ids NULL; toàn bộ candidate được lưu theo rank, kèm source file, target path, target symbol, checksum và reason. Source projection mới xóa candidate cũ. Target đổi hoặc bị xóa giữ snapshot và chuyển edge stale. Target tạo lại không được tự động nối lại nếu chưa có evidence.

Các edge lưu target path/symbol snapshot. API trả source/target path, symbol, checksum, resolution reason, method, confidence, resolver version, index version và graph version.

### 5. Reverse invalidation và re-resolve

Khi target file hoặc target symbol thay đổi, edge reverse bị stale, checksum/path/symbol snapshot cũ được giữ, facts version tăng, reconciliation job được enqueue cùng transaction, worker reconcile sau projection mới, rồi edge chuyển resolved, ambiguous hoặc unresolved theo evidence mới.

Resolver version thay đổi cũng tự tạo durable reconciliation request cho project có facts hiện tại.

### 6. Graph API

Đã hoàn thiện các route:
GET /api/projects/{id}/graph/callers
GET /api/projects/{id}/graph/callees
GET /api/projects/{id}/graph/references
GET /api/projects/{id}/graph/dependencies
GET /api/projects/{id}/graph/tests
GET /api/projects/{id}/graph/impact
POST /api/projects/{id}/graph/trace
GET /api/projects/{id}/graph/candidates/{relation}/{edge_id}

Mặc định API chỉ trả resolved với revision và checksum hiện tại. Các trạng thái khác phải opt-in. Trace có giới hạn depth, nodes, edges, files và timeout; timeout lúc tìm root cũng trả truncated=true với truncation_reason=timeout.

Test graph_api_projects_only_current_scoped_edges chứng minh API chỉ trả dữ liệu project được yêu cầu, không lộ dữ liệu project khác, trả evidence hiện tại và chuyển edge stale ra khỏi exact result mặc định.

### 7. Migration

Đã thêm migration 20261201001200_add_graph_publication_evidence và 20261201001300_add_graph_candidate_evidence.

Đã chạy trên MariaDB tạm riêng: full migration up, down tới revision 20261201001100, migration up lại, foreign keys candidate table và dữ liệu legacy giữ nguyên đều PASS. Legacy edge được reconcile thành unresolved nếu thiếu evidence. Không chạy down trên database đang phục vụ ForgeRust.

## Validation thực tế

Đã chạy cargo fmt --check, cargo check --all-targets và cargo test --all-targets --no-fail-fast.

Kết quả cuối cùng: 85 passed, 0 failed, 1 ignored. Migration test ignored đã được chạy riêng trên MariaDB tạm và PASS.

Các acceptance test bổ sung đều PASS: compare_and_publish_old_batch_rejected, reconciliation_crash_recovery, migration_up_down_and_atomic_retry, graph_api_projects_only_current_scoped_edges, running_worker_indexes_create_modify_delete, worker lifecycle/project isolation và server SIGTERM shutdown.

Warning còn lại chỉ là dead-code/unused dependency có sẵn; không làm test fail.

## Project 10 operational smoke

Đã kiểm tra read-only trên database hiện tại:

project 10 tồn tại, is_active=0, status=stopped.
index jobs: completed=3651, failed=2, skipped=32065.
worker process project 10: không chạy.
server process: đang chạy.

Vì project 10 đang stopped và không có worker, không tự ý bật worker hoặc clean rebuild trên project thật. Worker lifecycle và server shutdown đã được kiểm tra bằng fixture project riêng trong integration test.

## Kết luận

R6 đạt release gates về concurrency publish, atomic transaction, queue recovery, bounded retry, semantic evidence, ambiguous candidates, reverse re-resolution, Graph API, migration up/down và full validation. Code graph không còn dựa vào việc chọn symbol đầu tiên theo tên ngắn.

Phần operational smoke project 10 chỉ được kiểm tra trạng thái hiện tại; chưa chạy rebuild trên project thật vì project đang stopped và không có worker.

+

## Nghiệm thu bổ sung lần cuối

Ngày 2026-12-01, đã chạy lại tuần tự để loại bỏ cạnh tranh lock giữa các tiến trình Cargo:

- cargo fmt --check: PASS.
- cargo check --all-targets: PASS.
- cargo test --test graph_reconciliation -- --test-threads=1: 2 passed, 1 ignored.
- cargo test --test projects_api: 4 passed.
- cargo test --test worker_watcher: 1 passed.
- cargo test --all-targets --no-fail-fast: PASS, không còn failure; migration test được đánh dấu ignored trong suite nhưng đã chạy riêng trên MariaDB tạm và PASS.

Trong quá trình nghiệm thu phát hiện cạnh tranh lock khi hai consumer claim đồng thời. Đã bổ sung retry bounded cho claim_job với backoff 100/250/500ms. Chạy lại acceptance và full suite sau thay đổi đều PASS.

