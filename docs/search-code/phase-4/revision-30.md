# Giai đoạn 4 — Revision 30
## Hướng dẫn code tiếp sau báo cáo Revision 29

> Ngày: 2026-12-03
>
> Phạm vi: hoàn thiện các gap còn lại sau khi R29 đã PASS toàn bộ **in-process tests-relation mutation matrix**. R30 gom relation-specific CLI/HTTP parity, retry/failure handling và quyết định dứt điểm subprocess watcher scope; không lặp lại các case mutation đã PASS.
>
> MCP không thuộc revision này. Không tạo `src/mcp`, không thêm MCP dependency/test và không sửa MCP plan.

## 1. Đánh giá R29

### Đã PASS

```text
initial relation
modify test giữ hint
modify test bỏ hint
modify source
delete test
delete source
happy-path idempotency
project isolation
publication/search domain path
local full validation
```

R29 evidence:

```text
worker watcher: 7 passed, 1 ignored
search_code: 16 passed
search_api: 4 passed
all targets: PASS
validate-search-phase3.sh: PASS
```

### Còn thiếu

```text
relation-specific CLI/HTTP parity: DEFERRED
failure-injection retry atomicity: chưa chứng minh
subprocess watcher relation mutation: DEFERRED/BLOCKED
```

Kết luận:

```text
R29 nghiệm thu COMPLETE/PASS trong-process mutation matrix.
Phase 4 overall chưa full PASS vì ba gap trên.
```

## 2. Mục tiêu R30 — gom toàn bộ gap còn lại

R30 có ba workstream chạy trong cùng revision:

```text
A. CLI/HTTP parity cho relation=tests và mutation states
B. retry/failure atomicity hoặc phân loại BLOCKED có evidence
C. subprocess watcher relation: PASS thật hoặc BLOCKED dứt điểm
```

Không mở thêm relation semantics mới. Không sửa lại parser/repository mutation đã PASS nếu regression không chứng minh lỗi.

## 3. Workstream A — CLI/HTTP parity thật

### 3.1. Audit adapter hiện có

Đọc code thật:

```text
src/cli/commands/*
src/modules/tools/code_search.rs
src/modules/projects/*handler*.rs
tests/search_api.rs
tests/worker_watcher.rs
```

Xác minh CLI và HTTP đều gọi shared domain path:

```text
SearchRequest
 -> code_search::search
 -> SearchResponse
```

Không thêm SQL riêng vào CLI hoặc HTTP.

### 3.2. Fixture parity

Dùng fixture production/in-process đã có hoặc tạo fixture chung, không direct INSERT relation để ép adapter xanh.

Đối với từng state:

```text
current resolved relation
stale/non-current relation
modified source snapshot
modified test snapshot
deleted test endpoint
deleted source endpoint
ambiguous/unresolved nếu API expose non-resolved evidence
```

Gọi:

```text
CLI search --relation tests
HTTP authenticated search relation=tests
shared domain search relation=tests
```

So sánh canonical fields:

```text
path
symbol_key/name/kind nếu có
relation
resolution_status
resolution_reason
sha256/snapshot evidence
index_version
graph_version
related candidates nếu có
```

Cho phép khác biệt ở:

```text
JSON field ordering
CLI formatting/whitespace
transport envelope/status code
```

Không cho phép khác biệt ở semantic payload.

### 3.3. Auth/project scope

HTTP parity phải dùng auth/project scope thật:

```text
user được phép truy cập project A
request project B bị từ chối hoặc trả đúng scope contract
```

Không dùng token/secret hardcode trong test. Không log credential.

### 3.4. Parity matrix

Thêm bảng assertion:

| State | Shared search | CLI | HTTP |
|---|---|---|---|
| Current tests relation | equal semantics | equal | equal |
| Stale test snapshot | filtered/evidence contract | equal | equal |
| Stale source snapshot | filtered/evidence contract | equal | equal |
| Deleted test | no current relation | equal | equal |
| Deleted source | no current relation | equal | equal |
| Project isolation | scoped | equal | equal |

Nếu CLI hoặc HTTP chưa hỗ trợ `relation=tests`, đây là implementation gap phải sửa trong adapter dùng chung; không tạo query riêng.

## 4. Workstream B — retry/failure atomicity

### 4.1. Phân biệt happy-path và failure injection

R29 chỉ chứng minh:

```text
re-index cùng bytes không duplicate
```

Điều này chưa chứng minh:

```text
transaction rollback giữa file row và relation row
lease expiry/retry
partial relation insert
publication không xảy ra khi index transaction fail
```

R30 phải chọn một:

```text
B1. thêm failure injection test thật ở transaction boundary
B2. nếu codebase chưa có injection convention, audit và ghi rõ retry atomicity BLOCKED/PARTIAL
```

Không giả tạo lỗi bằng direct SQL test mutation.

### 4.2. Failure injection an toàn

Nếu triển khai B1, dùng hook nội bộ/test-only tại boundary production:

```text
sau file projection trước relation insert
sau relation mutation trước commit
sau facts_changed trước commit
```

Hook phải:

```text
chỉ active trong test/config rõ ràng
không ảnh hưởng production mặc định
không chứa secret
```

Assertion:

```text
forced failure -> transaction rollback
job không completed giả
không có relation resolved current với snapshot dở dang
retriable job chạy lại -> một logical relation
publication không vượt qua index version chưa commit
```

Nếu không có hook convention, không thêm cơ chế phức tạp chỉ để đủ checklist; ghi:

```text
happy-path idempotency: PASS
failure-injection atomicity: PARTIAL/BLOCKED
```

### 4.3. Lease/retry contract

Audit:

```text
job claim/lease expiry
attempt count
retry status
process_once error propagation
reconciliation retry
```

Test tối thiểu nếu production API hỗ trợ:

```text
job fail transient
retry cùng final checksum
relation count = 1
old snapshot không current
job final completed
```

Không dùng `#[ignore]` để biến retry gap thành PASS.

## 5. Workstream C — subprocess watcher quyết định dứt điểm

R29 còn một test ignored vì subprocess worker không tạo relation ổn định. R30 phải chọn rõ một trong hai kết quả:

### C1 — Đóng PASS subprocess

Cần evidence thật:

```text
FileService write
 -> watcher event
 -> source/test jobs
 -> subprocess worker claim/complete
 -> production relation row
 -> publication/search
```

Phải thu được:

```text
worker PID/process status
source job id/status/checksum
test job id/status/checksum
relation row/status/snapshots
publication metadata
search relation=tests
```

Không direct relation insert.

Observer có thể dùng:

```text
bounded tracing/pipe
production receipt hiện có
in-process observer chỉ khi scope ghi rõ không phải OS subprocess
```

Nếu dùng in-process evidence, không gọi subprocess PASS.

### C2 — Chốt BLOCKED và đóng scope

Nếu sau một instrumented run vẫn không chứng minh được subprocess relation path:

```text
subprocess watcher relation mutation: BLOCKED
```

Report phải ghi:

```text
first missing boundary
binary/process/job evidence
lý do kỹ thuật cụ thể
file:line production location
next fix nếu mở scope riêng
```

Không kéo dài trạng thái DEFERRED qua các revision sau. Có thể chốt:

```text
in-process tests relation lifecycle: PASS
subprocess watcher relation lifecycle: BLOCKED/OUT OF CURRENT RELEASE SCOPE
```

Đây là quyết định release hợp lệ nếu user/product không yêu cầu subprocess relation trong release hiện tại.

## 6. Không làm lại phần R29 đã PASS

R30 không được:

```text
viết lại parser target hint
đổi relation direction
nới search current guard
đổi snapshot semantics đã PASS
lặp lại sáu mutation cases chỉ để tăng số test
direct INSERT/UPDATE code_index_tests trong adapter/test
trộn MCP
```

Chỉ sửa R29 code khi regression từ Workstream A/B/C chứng minh lỗi thực.

## 7. Regression matrix sau R30

Chạy lại full matrix và thêm gap tests:

```text
R29 in-process mutation matrix: giữ nguyên PASS
CLI current tests relation parity
HTTP current tests relation parity
CLI/HTTP stale filtering parity
CLI/HTTP deleted endpoint parity
project auth/scope parity
failure/retry behavior
subprocess PASS hoặc BLOCKED decision
```

Acceptance matrix cuối phải tách:

| Capability | Status |
|---|---|
| In-process mutation matrix | PASS |
| Domain current/stale/delete guards | PASS |
| CLI/HTTP tests parity | PASS/PARTIAL |
| Happy-path idempotency | PASS |
| Failure atomicity | PASS/PARTIAL/BLOCKED |
| Subprocess watcher relation | PASS/BLOCKED |
| Rename graph publication | DEFERRED |
| MCP | OUT OF SCOPE |

## 8. Validation bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test worker_watcher --no-fail-fast -- --nocapture
cargo test --test search_code --no-fail-fast -- --nocapture
cargo test --test search_api --no-fail-fast -- --nocapture
cargo test --all-targets --no-fail-fast
./scripts/validate-search-phase3.sh
```

Nếu có CLI test riêng, chạy đúng target/convention của repository.

R30 report phải ghi:

```text
CLI/domain canonical comparison
HTTP/domain canonical comparison
auth/project scope result
failure injection có/không
retry final status/relation count
subprocess GO hoặc BLOCKED evidence
remote CI exact SHA/run/job/conclusion nếu commit/push
```

Không ghi secret hoặc full credential URI.

## 9. Acceptance R30

### FULL PASS trong phạm vi R30

```text
R29 full in-process mutation matrix vẫn PASS
CLI/HTTP relation=tests semantic parity PASS
project authorization/scope parity PASS
happy-path idempotency PASS
failure atomicity PASS hoặc limitation được release-approved rõ ràng
subprocess relation PASS hoặc được chốt BLOCKED ngoài release scope
local full regression PASS
remote CI đúng commit PASS
```

### PARTIAL/DEFERRED hợp lệ

```text
in-process matrix PASS
CLI/HTTP parity PASS
failure injection chưa có -> PARTIAL/BLOCKED rõ
subprocess BLOCKED nhưng tách ngoài current release scope
rename graph publication DEFERRED
MCP OUT OF SCOPE
```

### BLOCKED

```text
CLI/HTTP semantic mismatch
project authorization leak
stale/deleted relation trả current
retry tạo duplicate
failure publication current trước commit
subprocess bị claim PASS không evidence
secret xuất hiện trong diagnostic
MCP bị trộn vào R30
```

## 10. Thứ tự code R30

```text
1. Giữ nguyên R29 full mutation matrix làm regression.
2. Tạo shared canonical parity fixture.
3. Implement CLI/HTTP relation=tests parity.
4. Thêm auth/project isolation parity.
5. Audit retry/lease/failure boundary.
6. Thêm failure injection chỉ nếu codebase có convention phù hợp.
7. Chạy một instrumented subprocess run.
8. Chốt subprocess PASS hoặc BLOCKED, không để DEFERRED mơ hồ.
9. Chạy targeted/full/remote validation.
10. Commit scope R30 riêng, không trộn MCP.
11. Push branch riêng và xác nhận remote CI đúng SHA.
12. Viết `revision-30-rp.md` với release decision cuối.
```

## 11. Kết luận

R29 đã hoàn tất phần lớn code path thực chất:

```text
initial
 -> modify test
 -> modify source
 -> delete test/source
 -> isolation
 -> publication/search
```

R30 phải hoàn thiện phần product/release còn lại thay vì mở thêm mutation revision:

```text
shared domain
 -> CLI parity
 -> HTTP/auth parity
 -> retry/failure decision
 -> subprocess GO hoặc BLOCKED decision
 -> final release evidence
```

Không tiếp tục tách nhỏ từng hạng mục. Không claim Phase 4 full PASS khi parity, retry hoặc subprocess còn thiếu evidence; đồng thời không giữ một blocker subprocess ở trạng thái DEFERRED vô thời hạn nếu có thể chốt BLOCKED ngoài scope.
