# Giai đoạn 4 — Revision 31
## Hướng dẫn code tiếp sau báo cáo Revision 30

> Ngày: 2026-12-03
>
> Phạm vi: **release hardening và chốt acceptance Phase 4 theo scope đã xác minh**. R30 đã PASS in-process mutation matrix, CLI/HTTP parity, auth/project scope và lock-contention retry; subprocess watcher relation đã được chốt BLOCKED ngoài current release scope. R31 không quay lại điều tra subprocess và không lặp lại mutation cases.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R30

### Đã PASS

```text
R29 in-process tests-relation mutation matrix
current/stale/delete guards
CLI/HTTP relation=tests parity
auth/project scope parity
happy-path idempotency
lock-contention retry
```

### Đã chốt ngoài scope

```text
subprocess watcher relation lifecycle: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Không được dùng in-process evidence để claim subprocess PASS. Không tiếp tục giữ blocker này ở trạng thái DEFERRED.

### Còn cần quyết định/hardening

```text
failure-injection rollback atomicity: PARTIAL/BLOCKED
all-targets parallel MariaDB contention: một lần deadlock 1213
remote CI exact release evidence: cần xác nhận theo commit cuối
rename graph publication: DEFERRED, không thuộc tests relation release
```

## 2. Mục tiêu R31 — release-ready, không mở thêm feature

R31 phải hoàn thành một trong hai release decision rõ ràng:

### Option A — Hardened PASS theo verified scope

```text
in-process relation lifecycle: PASS
CLI/HTTP parity: PASS
lock retry: PASS
failure atomicity limitation: documented and accepted as PARTIAL/BLOCKED
subprocess watcher: explicitly out of scope
local/remote validation: PASS exact SHA
```

### Option B — BLOCKED

Chỉ dùng nếu regression chứng minh lỗi thực:

```text
stale/deleted relation current
CLI/HTTP semantic mismatch
lock retry duplicate/corruption
project scope leak
transaction error completes job falsely
remote CI failure on exact release SHA
```

Không mở thêm revision chỉ để thử lại cùng subprocess blocker đã được chốt ngoài scope.

## 3. Failure atomicity — quyết định theo convention, không thêm hook tùy tiện

### 3.1. Audit boundary hiện có

Đọc và ghi nhận code thật:

```text
src/worker/index_worker.rs
src/modules/code_index/index_repository.rs
src/modules/code_index/graph_reconciliation.rs
src/modules/code_index/job_queue.rs
```

Xác minh:

```text
replace_file transaction bao phủ file/symbol/relation/facts_changed
transaction commit trước queue.complete
SQL/repository error đi lên process_once
job fail không bị ghi completed
lock contention retry release transaction trước khi retry
reconciliation publish chỉ sau version guard
```

### 3.2. Không thêm failure hook nếu codebase chưa có convention

R30 đã ghi rõ chưa có failure-injection convention. R31 không thêm hook production phức tạp chỉ để đổi nhãn thành PASS.

Phân loại cuối:

```text
happy-path idempotency: PASS
lock-contention retry: PASS
failure-injection rollback: PARTIAL/BLOCKED — không có test hook convention
```

Chỉ triển khai failure injection nếu repository đã có pattern an toàn, ví dụ:

```text
dependency injection transaction boundary
existing test-only fault provider
configurable repository failure seam
```

Nếu không có, giữ limitation minh bạch và tập trung chứng minh error propagation bằng unit/static path tests hiện có.

### 3.3. Error propagation regression

Bổ sung hoặc kiểm tra test không cần fault injection:

```text
replace_file trả Err -> process_once không queue.complete
queue.fail/receipt ghi failed
transaction không publish current từ lỗi đã trả
```

Không giả lập bằng direct update `code_index_tests`.

## 4. MariaDB contention và test determinism

R30 ghi nhận một lần deadlock 1213 khi chạy all-targets song song, sau đó chạy tuần tự PASS. R31 phải phân biệt:

```text
transient environment contention
persistent product deadlock/regression
```

### 4.1. Validation protocol

Chạy targeted trước:

```bash
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
```

Sau đó full tuần tự:

```bash
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu CI convention bắt buộc parallel, chạy thêm parallel để quan sát retry. Không che deadlock bằng bỏ test hoặc `#[ignore]`.

### 4.2. Kiểm tra retry

Giữ assertions:

```text
1213/1205 retry bounded
transaction được release trước backoff
không duplicate relation/edge
final job/reconciliation status đúng
```

Nếu deadlock lặp lại ổn định ở cùng code path:

```text
BLOCKED product contention
```

Nếu chỉ xảy ra trong parallel database test và retry/serial rerun PASS:

```text
environment contention mitigated by validation protocol
không claim product failure nếu không có reproducible assertion failure
```

## 5. Giữ full in-process matrix làm release regression

Không viết lại matrix. R31 phải giữ hoặc gọi lại test R29:

```text
initial relation
modify test giữ hint
modify test bỏ hint
modify source
delete test
delete source
idempotency
project isolation
publication/search
```

Mỗi test tiếp tục cấm:

```text
direct INSERT/UPDATE code_index_tests
search guard bypass
cross-project query
```

Nếu một test R29 fail sau R31:

```text
không claim R31 PASS
sửa regression hoặc BLOCKED
```

## 6. CLI/HTTP parity regression

Giữ test R30:

```text
current relation=tests
stale test/source filtering
deleted endpoint filtering
project auth/scope
semantic JSON equality
```

Canonical comparison phải bỏ qua:

```text
JSON ordering
CLI whitespace
HTTP envelope/status transport details
```

Nhưng phải giữ equality cho:

```text
path
relation
resolution_status/reason
checksum/snapshot evidence
index_version
graph_version
related candidates
```

Không thêm SQL riêng vào CLI/HTTP. Nếu parity fail, lỗi là R31 BLOCKED.

## 7. Subprocess scope lock

R31 ghi rõ scope decision:

```text
subprocess watcher relation lifecycle: BLOCKED / OUT OF CURRENT RELEASE SCOPE
```

Không:

```text
bỏ #[ignore] test subprocess
claim in-process = subprocess
thêm observer mới chỉ để kéo dài revision
```

Nếu cần giữ test để tránh regression, để `#[ignore]` với lý do chính xác và report không tính là PASS capability.

Scope hiện tại được chấp nhận:

```text
production worker entrypoint in-process: PASS
FileService/queue/reconciliation domain path: PASS
OS subprocess watcher relation: BLOCKED/out of release scope
```

## 8. Rename và MCP

```text
rename-specific graph publication: DEFERRED
MCP: OUT OF SCOPE
```

Không mở rename tests trong R31 nếu không có requirement mới. Không tạo/sửa MCP code, dependency hoặc acceptance.

## 9. Remote CI và release evidence

Sau khi code/test R31 ổn định:

```text
commit scope R31
push branch riêng
xác nhận workflow chạy đúng HEAD SHA
kiểm tra MariaDB readiness
kiểm tra fmt/check/test/validation gates
ghi run ID/job URL/conclusion
```

Không ghi:

```text
GitHub token
DATABASE_URL
JWT secret
password
credential URI
```

Nếu remote CI chạy với SHA cũ:

```text
không dùng làm evidence R31
trigger/push đúng branch hoặc commit và kiểm tra headSha
```

## 10. Acceptance R31

### PASS theo verified release scope

```text
R29 in-process full matrix PASS
CLI/HTTP relation parity PASS
auth/project scope PASS
happy-path idempotency PASS
lock-contention retry PASS
error propagation không complete job giả
local targeted/full validation PASS
remote CI exact SHA PASS
subprocess relation BLOCKED và explicitly out of scope
failure-injection atomicity limitation documented
```

### PARTIAL hợp lệ

```text
failure-injection rollback chưa có convention -> PARTIAL/BLOCKED
subprocess watcher relation -> BLOCKED/out of scope
rename graph publication -> DEFERRED
```

R31 có thể được release-ready theo verified scope dù Phase 4 broader overall vẫn ghi:

```text
Phase 4 overall: PARTIAL theo scope, không claim subprocess/rename
```

### BLOCKED

```text
R29 matrix regression fail
CLI/HTTP semantic mismatch
project auth leak
stale/deleted relation trả current
retry duplicate hoặc transaction corruption
job completed sau index error
remote CI fail exact SHA
MCP bị trộn vào R31
secret xuất hiện trong diagnostic
```

## 11. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
./scripts/validate-search-phase3.sh
```

Nếu có failure-injection test convention thật, chạy thêm targeted target tương ứng. Nếu không có, report phải ghi rõ đã không tạo hook mới.

## 12. Thứ tự code R31

```text
1. Giữ nguyên R29/R30 tests làm regression.
2. Audit error propagation và transaction/queue completion ordering.
3. Chạy contention validation serial + parallel theo convention.
4. Sửa regression thực nếu có, không thêm abstraction speculative.
5. Chạy CLI/HTTP parity regression.
6. Chốt failure-injection limitation hoặc triển khai hook chỉ khi convention đã tồn tại.
7. Giữ subprocess BLOCKED/out of scope, không lặp investigation.
8. Chạy targeted/full local validation.
9. Commit scope R31 riêng, không trộn MCP.
10. Push branch riêng và xác nhận remote CI đúng SHA.
11. Viết `revision-31-rp.md` với release decision cuối.
```

## 13. Kết luận

R30 đã hoàn thành phần lớn capability thực tế. R31 không mở feature mới; nó chốt release evidence:

```text
in-process mutation matrix
 -> CLI/HTTP parity
 -> retry/error propagation
 -> deterministic validation
 -> remote CI exact SHA
 -> explicit subprocess/rename scope lock
```

Không tiếp tục tạo revision chỉ để lặp lại subprocess blocker đã được chốt ngoài scope. Không claim Phase 4 full PASS vượt quá evidence; nhưng có thể chốt release-ready theo verified in-process/domain scope nếu toàn bộ regression và remote CI đạt.
