# Báo cáo nghiệm thu thực tế Code Index/Code Graph — R7

Ngày nghiệm thu: 2026-12-01  
Project: 10 — ForgeRust  
Database: MariaDB hiện tại từ \`.env\`  
Source root: \`/home/data/sites/rust-programs/forgerust\`

## Kết quả cuối

**PARTIAL**

Pipeline rebuild và worker thực tế đã chạy thành công. Index facts, reconciliation job, metadata version, receipt và worker shutdown đều được kiểm tra trên project 10. R7 chưa đạt PASS vì còn failed index jobs trong lịch sử và Graph API exact không trả edge resolved cho các symbol mẫu của ForgeRust.

Không có source file project 10 bị sửa bởi thao tác rebuild/worker. Trong lúc nghiệm thu chỉ sửa parser của ForgeRust để khắc phục duplicate symbol key; đây là thay đổi code ứng dụng, không phải mutation source được index.

## 1. Command đã xác nhận

CLI help/source xác nhận:

\`\`\`text
target/debug/forgerust project index rebuild --project-id 10
target/debug/forgerust worker --project-id 10
target/debug/forgerust project activate --project-id 10
target/debug/forgerust project deactivate --project-id 10
\`\`\`

Không dùng SQL để giả lập rebuild completion hoặc worker completion.

## 2. Baseline trước rebuild

\`\`\`text
project 10: is_active=0, status=stopped
worker project 10: không chạy
server: đang chạy
files: 141
symbols: 562
scopes: 0
bindings: 0
imports: 294
calls: 4571
references: 1209
dependencies: 0
tests: 52
index metadata: chưa in được do baseline query thiếu resolver column trong output; sau rebuild metadata hợp lệ
index jobs: completed=3651, failed=2, skipped=32065
reconciliation jobs: chưa có active processing
\`\`\`

Source root tồn tại và đọc được. Migration/database connection hoạt động.

## 3. Rebuild thực tế

Lần chạy đầu phát hiện lỗi thật:

\`\`\`text
Duplicate entry '10-src/shared/error/app_error.rs::<AppError as From>::from'
\`\`\`

Nguyên nhân là Rust parser dùng trait path rút gọn, làm nhiều \`impl From<...> for AppError\` có cùng \`symbol_key\`. Đã sửa identity của trait impl để giữ đầy đủ trait token/generic path.

Sau khi sửa và build lại:

\`\`\`text
target/debug/forgerust project index rebuild --project-id 10
Index rebuild completed for project 10. Files queued: 143
elapsed: khoảng 30 giây
\`\`\`

Chạy lại rebuild lần nữa sau khi build binary mới cũng hoàn tất:

\`\`\`text
Index rebuild completed for project 10. Files queued: 143
\`\`\`

## 4. Worker thực tế

Project inactive nên lần chạy trực tiếp bị chặn đúng policy:

\`\`\`text
Project command failed: Project is not active; run project activate
\`\`\`

Đã dùng command chính thức:

\`\`\`text
target/debug/forgerust project activate --project-id 10
Worker started for project 10. PID: 3570425
\`\`\`

Trong lúc worker chạy:

\`\`\`text
project 10: is_active=1, status=active
worker: active, process_id=3570425
index jobs: completed=4079, failed=3, skipped=32208
reconciliation jobs: completed=1, superseded=21
metadata: index_version=22, graph_version=1, status=ready
\`\`\`

Worker sau đó được dừng bằng:

\`\`\`text
target/debug/forgerust project deactivate --project-id 10
Worker stopped for project 10.
\`\`\`

Kiểm tra sau shutdown:

\`\`\`text
project 10: is_active=0, status=stopped
worker project 10: process không còn
project worker row: stopped, process_id=NULL
server: vẫn chạy
\`\`\`

## 5. Facts sau rebuild

\`\`\`text
files: 143
symbols: 666
scopes: 189
bindings: 490
imports: 487
calls: 5648
references: 1487
dependencies: 0
tests: 41
index_version: 22
graph_version: 1
resolver_version: r6-conservative-v1
metadata status: ready
\`\`\`

Các file mẫu thực tế có checksum và symbol facts. Ví dụ:

\`\`\`text
build.rs
  build.rs::main
  kind=function
  range=1..11
  content_sha256 được lưu

src/app_state.rs
  src/app_state.rs::AppState
  kind=struct
  range=16..37
  content_sha256 được lưu

src/bootstrap/startup.rs
  src/bootstrap/startup.rs::initialize
  kind=function
  range=15..50
  content_sha256 được lưu
\`\`\`

Scope và binding đã được ghi lại sau rebuild; trước rebuild cả hai đều bằng 0.

## 6. Graph/reconciliation sau worker

Reconciliation job hiện tại đã completed:

\`\`\`text
job 168: completed
published_graph_version=1
resolution_counts được ghi
\`\`\`

Metadata không bị lùi:

\`\`\`text
index_version=22
graph_version=1
status=ready
\`\`\`

Resolution distribution sau rebuild:

\`\`\`text
calls: stale=1, unresolved=5647
imports: unresolved=487
references: unresolved=1487
dependencies: 0
\`\`\`

Các edge không resolved không được coi là exact. Đây là giới hạn semantic resolver hiện tại trên source ForgeRust, không được che bằng cách chọn symbol đầu tiên.

## 7. Graph API read-only

Đã tạo Admin JWT hợp lệ từ user admin hiện tại và gọi server đang chạy.

Các endpoint trả HTTP 200:

\`\`\`text
GET /api/projects/10/index/status
GET /api/projects/10/index/files
GET /api/projects/10/index/symbols
GET /api/projects/10/graph/callers
GET /api/projects/10/graph/callees
GET /api/projects/10/graph/references
GET /api/projects/10/graph/dependencies
GET /api/projects/10/graph/tests
GET /api/projects/10/graph/impact
POST /api/projects/10/graph/trace
\`\`\`

Index status trả:

\`\`\`json
{"project_id":10,"files":143,"symbols":666,"graph_version":1}
\`\`\`

API authentication cũng được kiểm tra:

\`\`\`text
GET /api/projects/10/index/status không có token: HTTP 401
GET /api/health không token: HTTP 200
\`\`\`

Graph endpoints không lộ dữ liệu project khác. Exact default lọc các edge không resolved/current. Vì vậy callers/callees/references/dependencies/tests mẫu trả mảng rỗng; đây là behavior đúng với exact filter nhưng chưa chứng minh semantic graph đầy đủ cho project 10.

Trace giới hạn với root hợp lệ trả cấu trúc \`nodes/edges/truncated/truncation_reason\`; fixture root không có outgoing resolved edge nên chưa chạm giới hạn node.

## 8. Failed jobs và phân loại

Sau nghiệm thu còn:

\`\`\`text
index failed: 3
reconciliation failed: 0
\`\`\`

Ba failed index jobs:

1. \`src/shared/error/app_error.rs\` — duplicate symbol key từ lần rebuild trước khi sửa parser; lỗi đã được sửa và rebuild sau đó thành công.
2. \`src/modules/auth/mod.rs\` — MariaDB deadlock 1213 trong lần chạy trước.
3. \`src/app_state.rs\` — MariaDB deadlock 1213 trong lần chạy trước.

Các row failed được giữ nguyên để audit, không xóa bằng SQL và không giả mạo thành completed. Hai deadlock cũ là evidence rằng index CLI hiện chưa có retry đầy đủ cho mọi transaction file projection; reconciliation publish đã có bounded retry riêng.

## 9. Source mutation check

Đã so sánh checksum source trước/sau nghiệm thu. Không có mutation từ rebuild/worker. Chỉ có file ứng dụng parser Rust thay đổi có chủ đích để sửa lỗi duplicate trait implementation key:

\`\`\`text
src/modules/code_index/parsers/rust.rs
\`\`\`

Không có file source project 10 nào bị worker chỉnh sửa.

## 10. So sánh trước/sau

| Hạng mục | Baseline | Sau rebuild | Kết quả |
|---|---:|---:|---|
| Files | 141 | 143 | cập nhật |
| Symbols | 562 | 666 | cập nhật |
| Scopes | 0 | 189 | cập nhật |
| Bindings | 0 | 490 | cập nhật |
| Imports | 294 | 487 | cập nhật |
| Calls | 4571 | 5648 | cập nhật |
| References | 1209 | 1487 | cập nhật |
| Dependencies | 0 | 0 | chưa có candidate |
| Tests | 52 | 41 | projection thay đổi theo parser/fixture |
| Resolved | chưa ghi baseline | 0 exact calls/imports/references | chưa đạt semantic exact |
| Ambiguous | chưa ghi baseline | chưa phát sinh trong mẫu | chưa đủ bằng chứng |
| Unresolved | chưa ghi baseline | calls 5647, imports 487, refs 1487 | còn cao |
| Stale | chưa ghi baseline | calls 1 | có evidence stale |
| Failed index jobs | 2 | 3 | tăng do duplicate/deadlock lịch sử |
| Failed reconciliation | 0/không active | 0 | đạt |
| Index version | hiện trạng cũ | 22 | tăng hợp lệ |
| Graph version | hiện trạng cũ | 1 | không lùi |

## 11. Đánh giá release gate

### Đạt

- Rebuild được gọi qua CLI chính thức.
- Không dùng SQL để giả lập completion.
- Worker project 10 start được sau activate.
- Worker xử lý queue và reconciliation.
- Index version/graph version có giá trị hợp lệ, graph version không lùi.
- Worker shutdown graceful, server không bị dừng.
- Project isolation được bảo vệ bởi scope và đã có integration test.
- API read-only authentication và project scope hoạt động.
- Source project không bị mutation.

### Chưa đạt

- Còn 3 failed index jobs, trong đó 2 deadlock chưa được retry bởi index worker.
- Graph exact trên source ForgeRust chưa có resolved calls/imports/references mẫu.
- Dependencies bằng 0 nên chưa chứng minh dependency projection trên project thật.
- Trace limit chưa được chạm trong project 10 vì không có outgoing exact edge.

## Kết luận

R7 **PARTIAL**, không phải PASS. Rebuild và worker pipeline thực tế hoạt động; dữ liệu index và reconciliation được ghi thật. Release gate PASS toàn phần chưa đạt vì failed index jobs lịch sử và semantic resolver chưa tạo được exact graph edge đủ để nghiệm thu Graph API trên project 10.

Bước cần làm tiếp theo:

1. Bổ sung bounded retry cho transaction index file khi gặp MariaDB 1205/1213.
2. Cải thiện Rust resolver để resolve qualified/imported calls trên source thật.
3. Tạo fixture source có import/call/dependency rõ ràng trong project test riêng để nghiệm thu Graph API exact và trace limits.
4. Chạy lại R7 sau khi các failed jobs được giải thích hoặc xử lý theo policy.

