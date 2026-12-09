# Code Read Phase 6 — Revision 5: Hoàn tất các gap còn lại sau process acceptance

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-4.md`  
> Trạng thái: **PROCESS ACCEPTANCE SLICE PASS — PHASE 6 OVERALL PARTIAL**

## 1. Kết luận từ report

Revision 4 đã có acceptance process boundary thật:

```text
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
1 passed, 0 failed, 0 ignored

cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
3 passed, 0 failed, 0 ignored

cargo check --all-targets  PASS
cargo fmt --check        PASS
git diff --check         PASS
```

Đã chứng minh:

```text
one daemon process owns the cache
client A warm -> client B read: exactly one miss and one hit
project isolation/context protection
unknown version rejection
malformed JSON bounded handling
oversized frame rejection without unbounded allocation
daemon survives malformed client
SIGTERM bounded exit and socket cleanup
restart creates cold process-local cache
current content is read after restart
```

Vì vậy process acceptance slice là `PASS`. Tuy nhiên Phase 6 tổng thể vẫn `PARTIAL` vì report còn ghi:

```text
code_search -> code_read through daemon: NOT OPENED
bridge currently exposes code_read and stats only
timeout fault-injection: NOT VERIFIED
forced-kill-mid-request: NOT VERIFIED
```

Revision 5 hướng dẫn xử lý đúng ba trạng thái này, không mở rộng ngoài daemon/bridge scope.

## 2. Mục tiêu Revision 5

Có hai hướng hợp lệ; phải chọn theo contract sản phẩm, không làm cả hai một cách không cần thiết:

### Hướng A — Đóng Phase 6 với scope `code_read` daemon hiện tại

Nếu Phase 6 chỉ có mục tiêu shared `CodeCache` cho `code_read`, giữ:

```text
code_read + stats bridge: PASS
code_search -> code_read through daemon: OUT OF SCOPE / NOT OPENED
```

Sau đó bổ sung timeout/cancellation evidence nếu đây là requirement bắt buộc của daemon contract.

### Hướng B — Mở rộng bridge để hỗ trợ live search-to-read

Chỉ chọn hướng này nếu daemon được yêu cầu làm transport cho cả `code_search` và `code_read`:

```text
client -> daemon code_search
      <- path/start_line/end_line/sha256
client -> daemon code_read bằng live metadata
      <- bounded content/checksum/range
```

Không được gọi `code_search -> code_read through daemon` là failure nếu bridge contract cố ý chỉ hỗ trợ `code_read` + `stats`; phải ghi `NOT OPENED` rõ ràng.

## 3. Workflow bắt buộc trước khi chỉnh

```text
code_search -> code_read -> locate bridge operations and process test target
             -> code_search -> code_read -> inspect dispatch/error/lifecycle callers
             -> reproduce missing timeout/kill/search requirement
             -> make smallest change
             -> code_search -> code_read -> verify changed symbols and tests
```

Kết quả search chỉ là evidence location. Đọc source theo `path/start_line/end_line/sha256` trước khi sửa. Không dựa vào tên operation hoặc report cũ để đoán bridge contract.

## 4. Nếu giữ bridge `code_read + stats` hiện tại

### 4.1. Timeout contract

Bổ sung subprocess test thật cho request deadline:

```text
1. start daemon thật;
2. tạo request hợp lệ nhưng giữ connection/handler quá deadline;
3. chờ bounded timeout;
4. assert client nhận timeout/daemon_unavailable theo contract;
5. assert daemon vẫn phục vụ request mới nếu policy yêu cầu;
6. assert không có task/request unbounded còn chạy.
```

Nếu cần delay để kích hoạt deadline, dùng test-only fault seam:

```text
bounded
explicitly test-only
không đổi normal production path
không sleep vô hạn
không leak source/secrets
```

Không coi timeout của test runner là timeout protocol. Phải có response/error hoặc process state chứng minh deadline của daemon.

### 4.2. Forced kill giữa request

Test failure lifecycle qua process thật:

```text
start daemon D
start client request
kill D trong lúc request đang chờ
client nhận bounded connection/daemon error
client không hang
socket stale được xử lý theo policy
restart D2
client kết nối lại và đọc content hiện tại
```

Phân biệt:

```text
graceful SIGTERM -> shutdown PASS
forced kill giữa request -> failure/recovery PASS nếu contract định nghĩa
```

Không dùng forced kill để claim graceful shutdown. Không gọi test PASS nếu chỉ kiểm tra child process đã chết mà không kiểm tra client response/timeout.

### 4.3. Cập nhật report nếu chỉ hoàn tất fault lifecycle

Ghi riêng:

```text
process acceptance: PASS
shared cache hit/miss: PASS
project isolation: PASS
restart/cold cache: PASS
timeout subprocess: PASS/FAIL
forced-kill recovery: PASS/FAIL
code_search -> code_read through daemon: NOT OPENED
```

Nếu toàn bộ requirement của Phase 6 là daemon-owned `code_read` cache, có thể đóng targeted Phase 6 mà không mở search transport, nhưng phải giữ `code_search -> code_read` là out of scope rõ ràng.

## 5. Nếu mở rộng bridge cho `code_search`

### 5.1. Giữ shared domain path

Không thêm SQL hoặc search logic riêng trong daemon adapter:

```text
bridge code_search request
  -> bounded SearchRequest
  -> trusted project scope
  -> code_search::search
  -> bounded SearchResponse
```

`code_read` vẫn đi qua:

```text
trusted project scope
  -> ReadCodeRequest
  -> read_with_cache(daemon-owned Arc<CodeCache>)
  -> FileService on miss/stale
```

### 5.2. Live handoff test

Fixture phải tạo/index source bằng production boundaries. Test phải:

```text
client A -> code_search(unique symbol)
response  -> lấy path/start_line/end_line/sha256 thật
client A/B -> code_read đúng metadata live
assert     -> content, checksum, line range, project scope
```

Không hard-code:

```text
path
line numbers
sha256
source excerpt
```

Nếu search result không có đủ metadata, không bịa thêm ở bridge; cập nhật contract/domain trước hoặc ghi `NOT VERIFIED`.

### 5.3. Handoff qua hai client

Để giữ bằng chứng process boundary:

```text
client A search -> lưu bounded metadata trong test harness
client B read  -> dùng metadata đó qua cùng daemon
```

Không truyền raw source qua test harness. Chỉ truyền path, line bounds, checksum và trusted context theo contract.

## 6. Security và isolation review

Sau mọi thay đổi, xác minh:

```text
cache key = (project_id, normalized_relative_path)
caller project override bị reject
absolute/traversal path bị reject
stats không leak raw source/absolute root/credentials
malformed client không làm daemon chết ngoài policy
socket owner/permission không bị nới lỏng
FileService vẫn là source read boundary
```

Không log request body đầy đủ nếu có thể chứa source/token. Error phải bounded và machine-readable.

## 7. Validation commands

Giữ các evidence đã PASS:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thêm test, chạy exact target mới:

```text
cargo test --test <verified_timeout_or_recovery_target> --no-fail-fast -- --nocapture --test-threads=1
```

Không dùng full-suite green claim để thay cho process-specific evidence. Ignored tests và known unrelated failures phải tách riêng.

## 8. Evidence classification

Report tiếp theo phải dùng bảng rõ ràng:

```text
Phase 6 daemon unit/protocol: PASS — 3 passed
Phase 6 daemon + two independent clients: PASS — 1 passed
Phase 6 shared cache hit/miss: PASS — one miss, one hit
Phase 6 project isolation: PASS
Phase 6 restart/cold cache: PASS
Phase 6 malformed/oversized frame: PASS
Phase 6 timeout subprocess: PASS/NOT VERIFIED
Phase 6 forced-kill recovery: PASS/NOT VERIFIED
Phase 6 code_search -> code_read through daemon: PASS/NOT OPENED
HTTP: OUT OF SCOPE
persistent/distributed cache: OUT OF SCOPE
HA: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Tổng trạng thái:

```text
PASS    -> mọi requirement trong scope đã có process evidence
PARTIAL -> process slice PASS nhưng timeout/kill/search requirement còn thiếu
FAIL    -> runtime test đã chạy và thất bại
NOT OPENED -> capability cố ý không thuộc bridge contract
```

Không đổi `NOT OPENED` thành `FAIL`; không đổi `PARTIAL` thành `PASS` khi requirement bắt buộc còn thiếu.

## 9. Definition of Done

### Nếu Phase 6 scope chỉ là `code_read` daemon

```text
1. one daemon + two clients PASS;
2. shared cache hit/miss PASS;
3. project isolation PASS;
4. restart/cold cache PASS;
5. malformed/oversized frame PASS;
6. timeout/recovery PASS nếu contract bắt buộc;
7. graceful shutdown/cleanup PASS;
8. FileService/shared domain/bounded limits preserved;
9. code_search bridge được ghi rõ NOT OPENED;
10. report không claim HTTP/persistent/HA/remote/production.
```

### Nếu Phase 6 scope bao gồm search/read handoff

Thêm bắt buộc:

```text
11. live code_search metadata được consume bởi code_read qua daemon;
12. handoff có project/checksum/range evidence;
13. two-client handoff không leak hoặc transform sai metadata.
```

## 10. Handoff

Theo report hiện tại:

```text
verified process acceptance slice: PASS
Phase 6 overall: PARTIAL
remaining: timeout fault-injection, forced-kill-mid-request,
           và live daemon search-to-read nếu contract yêu cầu
```

Khuyến nghị trước mắt: **không mở rộng bridge sang `code_search` nếu Phase 6 mục tiêu chính là shared `code_read` cache**. Hãy hoàn tất timeout/recovery evidence, ghi `code_search -> code_read through daemon` là `NOT OPENED`, rồi đóng Phase 6 đúng scope. Nếu sản phẩm bắt buộc search/read cùng daemon, thực hiện Hướng B và chỉ claim PASS sau live handoff test.
