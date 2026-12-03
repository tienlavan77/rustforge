# Giai đoạn 4 — Revision 2
## Hướng dẫn chỉnh sửa sau báo cáo Revision 1

> Ngày hướng dẫn: 2026-12-02
>
> Đối chiếu: `revision-1.md`, `revision-1-rp.md`, `tests-relation-schema-audit.md`.
>
> Kết luận R1: watcher filesystem/index flow đã có evidence PASS; live graph publication E2E vẫn `DEFERRED/PARTIAL` vì harness bị `FileNotFound` và đang `ignored`; tests relation semantics giữ `DEFERRED` vì thiếu publication/version/checksum semantics và response contract.

## 1. Đánh giá báo cáo Revision 1

### Đã đạt

- Đã audit flow watcher → durable job → worker → reconciliation → search.
- Đã tạo harness live graph thay vì suy luận từ watcher enqueue.
- Đã dùng bounded polling cho các trạng thái runtime.
- Đã giữ watcher filesystem/index acceptance ở trạng thái PASS.
- Đã xác minh bằng migration/repository thật rằng:

```text
code_index_tests.test_file_id -> code_index_files.id
code_index_tests.source_file_id -> code_index_files.id
project_id scope tồn tại
```

- Đã không đưa tests relation vào default search/API khi chưa có publication/version/checksum contract.
- Đã không tạo mock resolved row để ép PASS.

### Chưa đủ để nghiệm thu

R1 chưa được coi là hoàn tất vì:

```text
live graph E2E chưa chạy thành công;
FileNotFound chưa được phân loại root cause và sửa/test lại;
graph publication N -> N+1 chưa có runtime evidence;
checksum/index/graph evidence của mutation chưa được assert thành công;
remote CI status trong report R1 bị ghi là BLOCKED/PENDING nhưng cần đối chiếu lại với access/run thực tế hiện tại.
```

Không đổi status `Live graph revision E2E` thành PASS chỉ vì harness đã được viết.

## 2. P0 — Sửa harness live graph, không bỏ qua test

### 2.1. Phân loại chính xác `FileNotFound`

Đọc implementation và log/test output để xác định `FileNotFound` xảy ra ở stage nào:

```text
FileService::create_project_root
FileService::write/create source file
watcher registration/root path
worker read source path
index row lookup
reconciliation target lookup
search related query
fixture cleanup
```

Harness phải ghi evidence an toàn khi lỗi:

```text
project_id
fixture root đã tồn tại hay chưa
relative path
absolute root chỉ khi không chứa secret/user credential
watcher registered hay chưa
job_id/status nếu có
worker error/status
expected/observed checksum hoặc version
```

Không nuốt lỗi bằng `ignore`, không đổi `FileNotFound` thành success và không retry vô hạn.

### 2.2. Kiểm tra FileService boundary

`FileService::create_project_root` và `remove_project_root` vừa được thêm phải được đối chiếu với contract thật:

```text
root có nằm trong allowed workspace/project policy không;
create có tạo parent directory đầy đủ không;
relative path có bị normalize/traversal reject đúng không;
watcher và worker dùng cùng canonical root không;
cleanup có chạy sau worker stop không;
```

Nếu test tạo root ở path tạm nhưng worker dùng project root khác, sửa fixture wiring thay vì nới lỏng path confinement.

Không dùng current working directory ngầm định. Fixture phải truyền rõ:

```text
project_id
project_root
source_root
relative source path
```

### 2.3. Kiểm tra timing và registration order

Flow test phải bảo đảm thứ tự:

```text
create project/source root
register/start watcher
start worker hoặc managed worker fixture
write initial source files
wait initial indexing/reconciliation
assert initial current edge
mutate target
wait job/index/reconciliation/search revision
```

Không ghi file trước khi watcher đăng ký nếu acceptance đang kiểm tra event watcher. Nếu initial indexing dùng explicit enqueue, phải phân biệt explicit enqueue với watcher event trong evidence.

### 2.4. Bounded polling chuẩn hóa

Giữ bounded timeout, nhưng mỗi poll phải kiểm tra đúng stage:

```text
1. code_index_jobs row của đúng project/path
2. job status transition
3. code_index_files checksum mới
4. symbol/import row mới hoặc current
5. graph publication/version mới
6. CodeSearchTool/HTTP/CLI response mới
```

Không dừng ở `job completed`. Nếu stage 3–6 không xảy ra, test phải fail với diagnostic an toàn để xác định gap.

### 2.5. Tách các test acceptance

Không để một test ignored che toàn bộ pipeline. Tách tối thiểu:

```text
watcher_enqueues_mutation_job
worker_indexes_mutation
reconciliation_publishes_new_graph_revision
search_reads_new_graph_revision
```

Sau đó giữ một E2E test tổng hợp để chứng minh toàn chain. Các test con không thay thế E2E acceptance, nhưng giúp xác định stage hỏng.

## 3. P0 — Acceptance live graph sau khi sửa

Chạy trước hết Case A — modify target:

```text
initial resolved import/current edge
old target checksum + old graph/index publication
modify target Rust source
watcher job đúng project/path
worker claim/complete
new target checksum
new index/current metadata
new graph publication N+1
search related trả target checksum/version mới
old target evidence không còn current
```

Chỉ khi Case A PASS mới mở Case B — delete target:

```text
delete target
job và worker transition
old row/edge bị stale/deleted/non-current theo contract thật
search không trả target deleted như resolved/current
```

Rename chỉ thực hiện sau A/B nếu contract rename ổn định. Nếu chưa ổn định, ghi riêng `DEFERRED`, không làm mất evidence A/B.

## 4. P0 — Tests relation tiếp tục giữ DEFERRED

Schema audit R1 là đúng và đủ để chưa mở relation này:

```text
đã biết direction: test_file_id -> source_file_id
đã biết project scope
chưa có resolution/publication/version/checksum semantics
chưa có RelatedResult contract
```

Không được làm các thay đổi sau:

```text
không thêm tests vào related mặc định chỉ vì FK tồn tại;
không gọi `test_file_id/source_file_id` là graph edge current;
không dùng filename/symbol name để suy ra test relation;
không tạo checksum/version giả trong response;
không đổi status thành resolved nếu không có authoritative publication semantics.
```

### Nếu product bắt buộc tests relation

Khi có requirement riêng, tạo plan/migration proposal trước:

```text
xác định bảng authoritative cho test edge;
định nghĩa source/target direction;
định nghĩa resolution_status/reason;
định nghĩa index_version/graph_version hoặc equivalent publication guard;
định nghĩa source/test checksum snapshot;
định nghĩa stale/delete behavior;
định nghĩa RelatedResult/API/CLI mapping;
định nghĩa project isolation và authorization.
```

Migration chỉ được implement sau khi contract được duyệt và có fixture/integration test. Revision 2 hiện tại không tự mở migration này.

## 5. Sửa report evidence và trạng thái remote CI

`revision-1-rp.md` cần được cập nhật sau khi có test result mới, không cập nhật trước.

Report phải tách rõ:

```text
Watcher filesystem/index flow: PASS
Live graph publication N -> N+1: PASS hoặc DEFERRED/PARTIAL theo run thật
Tests relation schema direction: PASS audit
Tests relation semantics: DEFERRED
```

Phần Remote CI của R1 đang ghi:

```text
`gh` không được cài và không có GitHub access runtime
```

Nội dung này không còn phù hợp với evidence release đã có trong session trước đó. Sau khi có commit Phase 4 mới, phải kiểm tra lại bằng run thật và cập nhật:

```text
gh auth status
workflow/run metadata
MariaDB readiness
validation/fmt/check/test output
run ID/URL/conclusion
ignored tests
```

Không copy run Phase 3 để tuyên bố Phase 4 code PASS. Remote evidence phải trỏ đúng commit chứa Phase 4 changes.

## 6. Validation bắt buộc sau chỉnh sửa

### Local

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher -- --nocapture
cargo test --test search_code -- --nocapture
cargo test --test search_api -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu test live graph vẫn bị ignore, phải ghi rõ:

```text
ignore reason
root cause
stage chưa chạy
capability status DEFERRED/PARTIAL
```

`cargo test` xanh với test ignored không phải live graph PASS.

### Remote

Sau khi commit Phase 4 riêng:

```text
push branch
xác nhận push-triggered workflow run
chờ completed
đọc job/log
ghi run ID/URL/SHA đúng commit
```

Manual dispatch nếu token trả 403 không thay thế được push-triggered run; nhưng push-triggered run thành công vẫn là evidence hợp lệ.

## 7. Deliverable Revision 2

Sau khi thực hiện chỉnh sửa, tạo:

```text
docs/search-code/giai-doan-4/revision-2-rp.md
```

Report R2 phải có:

```text
root cause FileNotFound
files/code changed
fixture lifecycle và registration order
job status transitions
old/new checksum
old/new index/graph/publication version
search response evidence
Case A modify status
Case B delete status nếu đã chạy
Tests relation status
local validation output
remote run ID/URL/SHA
ignored/failing tests
final PASS/PARTIAL/DEFERRED decision
```

## 8. Acceptance decision cho R2

### PASS

Chỉ khi:

```text
live graph E2E Case A chạy thật
worker/index/reconciliation/publication N -> N+1 được assert
search trả checksum/version mới
stale old evidence bị loại
remote CI của đúng commit PASS
```

Tests relation vẫn có thể `DEFERRED`; điều đó không ngăn live graph PASS.

### PARTIAL/DEFERRED

Nếu sau sửa vẫn không chạy được:

```text
Watcher filesystem/index flow: PASS
Live graph publication: DEFERRED/PARTIAL với root cause cụ thể
Tests relation semantics: DEFERRED với schema audit
```

Đây là kết luận trung thực và không làm giảm Phase 3 bounded release.

### BLOCKED

```text
FileNotFound bị nuốt/ignore không có root cause;
stale edge vẫn trả current;
job complete nhưng publication không được xác minh mà report claim PASS;
project/candidate/test relation leak;
remote report trỏ sai commit;
secret xuất hiện trong diagnostic.
```

## 9. Thứ tự chỉnh sửa đề xuất

```text
1. Reproduce FileNotFound và xác định stage hỏng.
2. Sửa fixture root/path/registration tối thiểu, giữ FileService confinement.
3. Tách stage tests và giữ bounded polling.
4. Chạy Case A modify đến khi có checksum/version/publication/search evidence.
5. Chạy Case B delete nếu A PASS.
6. Không mở tests relation; giữ DEFERRED theo schema audit.
7. Chạy full local validation.
8. Commit Phase 4 R2 trên branch riêng.
9. Push và xác nhận remote CI đúng SHA.
10. Viết `revision-2-rp.md` bằng evidence thực tế.
```

## 10. Kết luận

R1 đã đi đúng hướng nhưng chưa nghiệm thu live graph. R2 không cần mở thêm feature; cần sửa độ tin cậy của harness và phân loại chính xác `FileNotFound`.

Trạng thái mặc định trước evidence mới:

```text
Watcher filesystem/index flow: PASS
Live graph revision E2E: DEFERRED/PARTIAL
Tests relation semantics: DEFERRED
Semantic/FULLTEXT/cursor/cache: chưa mở
```
