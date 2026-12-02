# Hướng dẫn nghiệm thu thực tế Code Index và Code Graph — R7

> R7 được xây dựng từ báo cáo:
>
> - [`docs/code-index-graph-issue-r6-rp.md`](code-index-graph-issue-r6-rp.md)
> - [`docs/code-index-graph-issue-r6.md`](code-index-graph-issue-r6.md)
>
> R6 đã báo cáo các release gate tự động đạt, nhưng **chưa chạy rebuild thực tế trên project 10**. R7 tập trung vào nghiệm thu end-to-end trên project thật: rebuild, worker, re-index, reconciliation và kiểm tra graph sau cùng.

## 1. Mục tiêu R7

R7 phải xác nhận bằng dữ liệu thực tế rằng pipeline sau hoạt động hoàn chỉnh:

```text
Project 10
  -> tạo rebuild jobs
  -> worker index file
  -> ghi file/symbol/scope/binding facts
  -> enqueue reconciliation jobs
  -> worker reconcile graph
  -> publish graph version
  -> ghi receipt/metrics
  -> kiểm tra API và checksum
```

R7 không chỉ kiểm tra process có start. Phải chứng minh:

- File được re-index thật.
- Symbol/scope/binding được cập nhật.
- Graph edge được reconcile lại.
- Stale/ambiguous/unresolved status phản ánh đúng.
- Index version và graph version tăng hợp lệ.
- Job không mất hoặc duplicate bất thường.
- Worker không cross-project.
- Source code không bị sửa bởi thao tác rebuild.

## 2. Phạm vi an toàn

### 2.1. Được phép thay đổi

Rebuild project 10 được phép thay đổi dữ liệu trong các bảng:

```text
code_index_files
code_index_symbols
code_index_scopes
code_index_bindings
code_index_imports
code_index_calls
code_index_references
code_index_dependencies
code_index_tests
code_index_metadata
code_index_jobs
code_graph_reconciliation_jobs
code_index_receipts
```

### 2.2. Không được tự ý thay đổi

Không được:

- sửa source file của project 10;
- sửa project metadata hoặc `projects.status` nếu không cần thiết;
- chạy down migration;
- xóa toàn bộ index bằng SQL trực tiếp;
- kill toàn bộ `forgerust-server` nếu chỉ cần worker project 10;
- bật worker project 10 nếu chưa kiểm tra command/config;
- dùng graph để tự động mutation source.

## 3. Điều kiện trước khi chạy

Trước khi rebuild phải kiểm tra:

```text
1. Project 10 tồn tại.
2. Project 10 có source_folder/root hợp lệ.
3. Database connection hoạt động.
4. Migration hiện tại đã áp dụng.
5. Không có worker project 10 đang chạy.
6. Không có rebuild/reconciliation job nguy hiểm đang processing.
7. Có đủ disk/database capacity.
8. Working tree/source không bị thay đổi bởi thao tác nghiệm thu.
```

Các lệnh kiểm tra phải chỉ đọc:

```bash
ps -eo pid,ppid,stat,etime,cmd
cargo run --bin forgerust -- project index --help
cargo run --bin forgerust -- project graph --help
git status --short
```

Nếu command CLI khác với tài liệu, phải dùng command thực tế trong `--help`, không tự suy đoán.

## 4. Ghi baseline trước rebuild

Ghi lại baseline của project 10:

```text
project status/is_active
index_version
graph_version
resolver_version
file count
symbol count
scope count
binding count
import count
call count
reference count
dependency count
test count
resolved count
ambiguous count
unresolved count
stale count
```

Ghi queue count:

```text
index jobs:
  pending
  processing
  completed
  failed
  skipped

reconciliation jobs:
  pending
  processing
  completed
  failed
```

Ghi process:

```text
worker project 10: running/not running
server: running/not running
```

Lưu baseline vào log nghiệm thu hoặc receipt, không sửa source để lưu baseline.

## 5. Xác nhận command rebuild

Codex phải xác định command rebuild bằng source/CLI help trước khi chạy.

Ưu tiên command chính thức:

```bash
forgerust project index rebuild --project-id 10
```

Nếu project dùng binary build local:

```bash
cargo run --bin forgerust -- project index rebuild --project-id 10
```

Không được:

```text
- query rồi tự insert job bằng SQL nếu CLI/service đã có;
- gọi private function bằng script tạm;
- chạy full database reset;
- dùng command không tồn tại chỉ vì tài liệu cũ ghi như vậy.
```

Nếu chưa có command rebuild thật, phải ghi rõ:

```text
BLOCKED: CLI rebuild chưa được triển khai hoặc command không khớp.
```

Khi đó sửa service/CLI trước, không giả lập kết quả nghiệm thu.

## 6. Quy trình rebuild project 10

### Bước 1 — Dừng worker project 10 nếu đang chạy

Nếu worker project 10 đang chạy:

```text
1. Gửi shutdown graceful đúng cơ chế của project.
2. Chờ process thoát.
3. Xác nhận không còn process `forgerust worker --project-id 10`.
4. Không dừng server nếu server không phải worker cần dừng.
```

Nếu worker không chạy, ghi nhận:

```text
worker project 10: not running before rebuild
```

### Bước 2 — Chạy rebuild qua CLI/service

Chạy rebuild theo command đã xác nhận. Nếu rebuild tạo durable jobs rồi thoát, ghi:

```text
rebuild command completed
jobs created: N
```

Nếu CLI chạy đồng bộ, theo dõi tới terminal status:

```text
completed
failed
skipped
```

### Bước 3 — Kiểm tra job creation

Sau rebuild request phải thấy jobs của project 10:

```text
project_id = 10
path thuộc source folder
status = pending/processing/completed
```

Không được có job của project khác bị claim hoặc cập nhật.

### Bước 4 — Khởi động worker project 10

Chạy worker bằng command chính thức:

```bash
forgerust worker --project-id 10
```

Hoặc binary local:

```bash
cargo run --bin forgerust -- worker --project-id 10
```

Worker phải chạy ở background có log capture rõ ràng. Ghi lại PID và command đầy đủ.

Không dùng `timeout` ngắn đến mức worker không kịp xử lý queue. Nếu cần dừng, dùng graceful shutdown theo cơ chế của worker.

### Bước 5 — Theo dõi index worker

Theo dõi tới khi:

```text
code_index_jobs.pending = 0
code_index_jobs.processing = 0
```

Hoặc tới terminal state đã xác định:

```text
completed + skipped + failed = total jobs
```

Nếu có failed job:

```text
- ghi path;
- ghi attempts;
- ghi error;
- không tự xóa failed job;
- phân loại lỗi transient/permanent;
- chỉ retry theo policy.
```

### Bước 6 — Theo dõi reconciliation worker

Sau file projection, phải có reconciliation jobs. Theo dõi tới khi:

```text
reconciliation pending = 0
reconciliation processing = 0
```

Đối với failed reconciliation:

```text
- giữ lại error/receipt;
- kiểm tra stale snapshot;
- kiểm tra deadlock retry;
- không coi job failed là rebuild pass.
```

### Bước 7 — Dừng worker sau nghiệm thu

Sau khi queue terminal:

```text
1. Gửi graceful shutdown.
2. Chờ worker exit.
3. Xác nhận process worker project 10 không còn.
4. Giữ server nguyên trạng.
```

Chỉ để worker chạy nền nếu người vận hành yêu cầu rõ ràng.

## 7. Kiểm tra re-index thực tế

Re-index pass phải chứng minh không chỉ job completed.

### 7.1. File index

Kiểm tra:

```text
path tồn tại trong source
sha256 khớp FileService hiện tại
size_bytes khớp
indexed_at mới hơn thời điểm rebuild
index_version hợp lệ
```

Chọn mẫu tối thiểu:

```text
- một Rust file;
- một file có import;
- một file có function call;
- một file có test;
- một file unsupported/excluded nếu project có.
```

### 7.2. Symbol/scope/binding

Với file Rust mẫu, kiểm tra:

```text
symbol name
kind
start_line/end_line
symbol_key
parent_symbol_id
scope
binding
content_sha256
```

Không coi số lượng symbol tăng là bằng chứng semantic đúng. Phải kiểm tra một vài symbol cụ thể bằng source thật.

### 7.3. Graph edge

Kiểm tra mẫu các relation:

```text
imports
calls
references
dependencies
tests
```

Mỗi edge mẫu phải có:

```text
source path
source line/range
target path/symbol nếu resolved
status
reason
confidence
source checksum
target checksum
index version
graph version
```

### 7.4. Revision consistency

Kiểm tra:

```text
edge.source_sha256 == current source file sha256
edge.target_sha256 == current target file sha256 khi target tồn tại
edge.index_version <= current index_version
graph_version không lùi
```

Edge stale/unresolved/ambiguous không được coi là exact.

## 8. Kiểm tra Graph API sau rebuild

Gọi API read-only của project 10 bằng authentication phù hợp:

```http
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
```

Kiểm tra:

```text
- response project_id đúng 10;
- không lộ dữ liệu project khác;
- exact mặc định chỉ gồm resolved/current revision;
- stale/ambiguous/unresolved chỉ xuất hiện khi opt-in;
- trace có depth/node/edge/file/timeout limit;
- trace báo truncated nếu bị giới hạn;
- response có checksum/status/version.
```

Không thực hiện API mutation trong nghiệm thu này.

## 9. Kiểm tra worker không cross-project

Tạo hoặc sử dụng job kiểm thử project khác nếu fixture cho phép. Trong khi worker project 10 chạy:

```text
- job project 10 được xử lý;
- job project khác không bị claim;
- metadata project khác không đổi;
- receipt project khác không phát sinh;
- graph query project 10 không trả target project khác.
```

Nếu không thể tạo fixture project khác an toàn, kiểm tra bằng query read-only và test isolation hiện có; ghi rõ giới hạn.

## 10. Kiểm tra crash recovery thực tế

Không cố tình kill server production. Dùng worker test hoặc fixture riêng nếu cần.

Nếu được phê duyệt cho worker project 10:

```text
1. Đảm bảo job đang processing và có thể retry.
2. Dừng worker graceful/controlled theo runbook.
3. Chờ lease hết hạn hoặc dùng recovery policy đã có.
4. Bật lại worker.
5. Xác nhận job tiếp tục và không duplicate projection.
```

Không dùng `kill -9` trên production project 10 nếu chưa có backup và phê duyệt rõ.

## 11. Xử lý failed/deadlock

### Transient

```text
ER_LOCK_DEADLOCK
ER_LOCK_WAIT_TIMEOUT
```

Expected:

```text
retry bounded
backoff/jitter
transaction rollback trước retry
job không mất
```

### Permanent

```text
invalid source
parser error
foreign key error
unsupported language
authorization/schema error
```

Expected:

```text
job failed/skipped đúng contract
không retry vô hạn
receipt có error
```

Rebuild chỉ pass nếu failed jobs đã được giải thích và nằm trong acceptance policy. `failed > 0` không được tự động gọi là pass.

## 12. So sánh trước và sau

Tạo bảng kết quả:

| Hạng mục | Baseline | Sau rebuild | Kết quả |
|---|---:|---:|---|
| Files |  |  |  |
| Symbols |  |  |  |
| Scopes |  |  |  |
| Bindings |  |  |  |
| Imports |  |  |  |
| Calls |  |  |  |
| References |  |  |  |
| Dependencies |  |  |  |
| Tests |  |  |  |
| Resolved |  |  |  |
| Ambiguous |  |  |  |
| Unresolved |  |  |  |
| Stale |  |  |  |
| Failed jobs |  |  |  |
| Reconciliation failed |  |  |  |
| Index version |  |  |  |
| Graph version |  |  |  |

Không kết luận graph tốt hơn chỉ vì `broken` giảm. Phải xem thêm:

```text
false-positive target
ambiguous count
source/target checksum
resolution reason
fixture/API evidence
```

## 13. Điều kiện nghiệm thu R7

### Rebuild

- Rebuild được gọi qua CLI/service chính thức.
- Không query trực tiếp để giả lập completion.
- Không sửa source.
- Jobs được tạo đúng project.
- Worker xử lý tới terminal state.

### Re-index

- SHA-256 khớp source hiện tại.
- Symbols/scopes/bindings được cập nhật.
- Index version hợp lệ.
- Không duplicate projection bất thường.

### Reconciliation

- Reconciliation jobs được enqueue và xử lý.
- Graph version tăng hợp lệ, không lùi.
- Edge status/evidence/checksum có thể kiểm chứng.
- Stale/ambiguous/unresolved không bị coi là exact.

### Worker

- Worker project 10 chạy được.
- Không cross-project.
- Lease/attempts hoạt động.
- Failed/deadlock được xử lý đúng.
- Worker shutdown không làm mất job.

### API

- API project 10 trả graph mới sau rebuild.
- Caller/callee/reference/dependency/test/impact/trace hoạt động theo contract.
- Trace limits hoạt động.
- Không lộ project khác.

### Vận hành

- Có baseline và post-rebuild report.
- Có receipt.
- Có queue/graph/index version evidence.
- Có log worker/reconciliation.
- Không tự ý để worker chạy sau test nếu chưa được yêu cầu.

## 14. Release gate R7

### PASS

Chỉ đánh dấu `PASS` khi:

```text
- rebuild project 10 thực sự đã chạy;
- worker project 10 thực sự đã xử lý jobs;
- reconciliation thực sự đã xử lý graph jobs;
- index và graph version cập nhật hợp lệ;
- API read-only trả dữ liệu mới và đúng scope;
- không có failed job chưa phân loại;
- không có graph version lùi;
- không có source mutation ngoài ý muốn.
```

### BLOCKED

Đánh dấu `BLOCKED` nếu:

```text
- CLI rebuild không tồn tại;
- project 10 không active hoặc source root không đọc được;
- database không kết nối;
- worker không start;
- queue bị kẹt không recovery;
- còn failed jobs chưa biết nguyên nhân;
- API không phản ánh graph version mới;
- có nguy cơ làm thay đổi source hoặc dữ liệu project ngoài scope.
```

### PARTIAL

Đánh dấu `PARTIAL` nếu:

```text
- rebuild/index pass nhưng reconciliation chưa hoàn tất;
- worker xử lý được một phần nhưng còn failed jobs đã biết nguyên nhân;
- API mới kiểm tra được một phần endpoint;
- operational smoke pass nhưng crash recovery trên project thật chưa chạy.
```

Không chuyển `PARTIAL` thành `PASS` chỉ vì process exit code bằng 0.

## 15. Mẫu báo cáo nghiệm thu R7

```text
Project: 10
Date:
Operator:
Source revision:
Database:

Before:
- project status:
- worker status:
- index_version:
- graph_version:
- index jobs:
- reconciliation jobs:

Actions:
- rebuild command:
- worker command:
- worker pid:
- start time:
- stop time:

After:
- files indexed:
- symbols:
- scopes:
- bindings:
- resolved:
- ambiguous:
- unresolved:
- stale:
- index_version:
- graph_version:
- failed index jobs:
- failed reconciliation jobs:

API checks:
- index status:
- symbols:
- callers:
- callees:
- references:
- dependencies:
- tests:
- impact:
- trace:

Worker checks:
- project isolation:
- lease recovery:
- retry:
- shutdown:

Result:
- PASS / PARTIAL / BLOCKED
- known limitations:
- failed paths/errors:
- source mutation: none/describe
```

## 16. Thứ tự thực hiện R7

```text
1. Xác nhận CLI rebuild/index/worker bằng --help và source.
2. Kiểm tra process/database/project 10 read-only.
3. Ghi baseline index/graph/job/worker.
4. Dừng worker project 10 nếu đang chạy.
5. Chạy rebuild project 10 qua CLI/service chính thức.
6. Khởi động worker project 10.
7. Theo dõi index jobs tới terminal state.
8. Theo dõi reconciliation jobs tới terminal state.
9. Kiểm tra file/symbol/scope/binding/checksum.
10. Kiểm tra graph status/evidence/version.
11. Kiểm tra Graph API read-only.
12. Dừng worker graceful sau nghiệm thu.
13. So sánh baseline/post-rebuild.
14. Ghi báo cáo PASS/PARTIAL/BLOCKED.
15. Chỉ gọi R7 production smoke pass khi mọi release gate đạt.
```

## Kết luận

R7 là bước chuyển từ báo cáo test tự động sang nghiệm thu trên project thật. Không được chỉ nói “worker chạy” hoặc “rebuild thành công”. Phải chứng minh toàn bộ chuỗi:

```text
rebuild request
  -> durable index jobs
  -> worker processing
  -> file/symbol facts
  -> reconciliation jobs
  -> graph publish
  -> API projection
  -> checksum/version verification
  -> safe worker shutdown
```

Kết quả cuối cùng phải được phân loại trung thực:

```text
PASS    = toàn bộ pipeline project 10 đã được xác nhận
PARTIAL = một phần pipeline pass, còn giới hạn đã biết
BLOCKED = không thể nghiệm thu an toàn hoặc thiếu điều kiện
```
