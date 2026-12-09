# Code Read Phase 6 — Revision 7: Hướng dẫn đóng phase và handoff

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-6/revision-6.md`  
> Trạng thái: **FINAL HANDOFF — SCOPED `code_read` DAEMON ACCEPTANCE COMPLETE**

## 1. Kết luận từ report

Report đã xác nhận đầy đủ acceptance cho daemon/bridge `code_read` trong scope hiện tại:

```text
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
1 passed, 0 failed, 0 ignored

cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
3 passed, 0 failed, 0 ignored

cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored

cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
8 passed, 0 failed, 0 ignored

cargo check --all-targets  PASS
cargo fmt --check        PASS
git diff --check         PASS
```

Evidence đã PASS:

```text
daemon unit/protocol: PASS — 3 tests
daemon + two independent clients: PASS — 1 process test
shared cache hit/miss: PASS — one miss, one hit
project isolation: PASS
restart/cold cache: PASS
malformed/oversized frame: PASS
timeout subprocess: PASS
forced-kill recovery: PASS
SIGTERM/socket cleanup: PASS
```

Report kết luận scoped daemon acceptance đã complete. `code_search -> code_read through daemon` là `NOT OPENED by contract`, không phải runtime failure; bridge hiện chỉ expose `code_read` và `stats`.

## 2. Quyết định đóng Phase 6

Có thể đóng Phase 6 ở scoped target:

```text
Phase 6 daemon-owned code_read cache: PASS
Phase 6 cross-process shared-cache: PASS
Phase 6 two-client process acceptance: PASS
Phase 6 lifecycle/failure acceptance: PASS
```

Không để chữ `PARTIAL` gây hiểu nhầm. Nếu report vẫn ghi `overall Phase 6: PARTIAL`, phải kèm giải thích chính xác:

```text
PARTIAL only relative to a future optional daemon-side code_search requirement.
The current scoped code_read daemon contract is complete.
```

## 3. Contract đã được nghiệm thu

### 3.1. Shared owner

```text
daemon process
  -> one Arc<CodeCache>
  -> independent bridge client A
  -> independent bridge client B
```

Client A warm và client B read cùng project/path đã tạo đúng một miss và một hit theo stats counter. Đây là cross-process evidence thật, không phải hai request trong cùng process.

### 3.2. Isolation và security

Đã nghiệm thu:

```text
project_id nằm trong cache identity
project B không override được daemon project A context
FileService vẫn là source-read boundary
malformed/oversized input bị bounded
stats không leak source/root/credentials
Unix socket ownership/cleanup đúng policy
```

Không thêm direct filesystem, adapter SQL hoặc persistent cache vào bridge.

### 3.3. Failure/lifecycle

Đã nghiệm thu:

```text
bounded request deadline
forced SIGKILL giữa request không làm client hang
restart sau forced termination
cold cache sau restart
đọc current content qua FileService
SIGTERM graceful exit
socket cleanup
```

Không suy ra high availability hoặc distributed recovery từ các test này.

## 4. Phạm vi cố ý không mở

Giữ các trạng thái sau trong report:

```text
code_search -> code_read through daemon: NOT OPENED by contract
HTTP: OUT OF SCOPE
persistent/disk cache: OUT OF SCOPE
multi-host distributed cache: OUT OF SCOPE
HA/leader election: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Phase 5 đã PASS `code_search -> code_read` qua MCP stdio thật. Phase 6 không cần lặp lại flow đó khi daemon contract chỉ sở hữu `code_read` và `stats`.

Không mở daemon-side `code_search` chỉ để làm cho một bảng checklist có thêm PASS.

## 5. Hướng dẫn sau khi đóng phase

Không sửa production code Phase 6 nếu không có requirement hoặc reproduction mới. Những invariant phải giữ trong mọi thay đổi sau này:

```text
one daemon-owned Arc<CodeCache)
(project_id, normalized_relative_path) isolation
FileService source boundary
bounded frame/request/response
bounded timeout/concurrency
no stale fallback after refresh failure
safe socket ownership and cleanup
```

Nếu thay đổi bridge, phải chạy lại tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::tools::code_read_daemon --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm project scope, FileService hoặc cache freshness, phải chạy thêm targeted suite tương ứng và ghi passed/failed/ignored riêng.

## 6. Nếu tương lai cần daemon-side `code_search`

Đây là feature/workstream mới, không phải gap của Phase 6 hiện tại. Phải lập plan mới trước khi code:

```text
bounded SearchRequest over bridge
trusted project scope for search
shared code_search::search domain path
live path/start_line/end_line/sha256 metadata
code_read consumption through same daemon
cross-project search/read isolation
```

Acceptance mới phải chứng minh bằng process thật:

```text
client A -> daemon code_search
       <- live metadata
client B/A -> daemon code_read
       <- bounded content/checksum/range
```

Không hồi tố thay đổi Phase 6 scoped result.

## 7. Evidence table cuối cùng

Report/handoff nên giữ bảng sau:

```text
Phase 5 in-process MCP: PASS
Phase 5 MCP stdio code_search -> code_read: PASS
Phase 6 daemon unit/protocol: PASS — 3 tests
Phase 6 daemon + two independent clients: PASS — 1 process test
Phase 6 shared cache hit/miss: PASS — one miss, one hit
Phase 6 project isolation: PASS
Phase 6 restart/cold cache: PASS
Phase 6 malformed/oversized frame: PASS
Phase 6 timeout subprocess: PASS
Phase 6 forced-kill recovery: PASS
Phase 6 daemon-side code_search: NOT OPENED by contract
HTTP/persistent/distributed/HA: OUT OF SCOPE
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

## 8. Definition of Done

Phase 6 scoped handoff hoàn tất khi:

```text
1. Daemon process thật sở hữu một Arc<CodeCache>.
2. Hai client process độc lập đã được kiểm tra.
3. Shared miss/hit đã có counter evidence.
4. Project isolation và caller override rejection PASS.
5. Malformed/oversized frame PASS.
6. Timeout subprocess PASS.
7. Forced-kill recovery PASS.
8. Graceful shutdown/socket cleanup PASS.
9. Restart/cold-cache/current-content PASS.
10. Phase 5 regression PASS.
11. Code_search daemon scope được ghi rõ NOT OPENED.
12. HTTP, persistent/distributed cache, HA, remote CI và production SLO không bị claim.
```

## 9. Handoff

Phase 6 được bàn giao với kết luận:

```text
SCOPED PHASE 6 ACCEPTANCE: PASS
DAEMON-OWNED CODE_READ CACHE: PASS
CROSS-PROCESS SHARED CACHE: PASS
DAEMON-SIDE CODE_SEARCH: NOT OPENED
```

Nếu sản phẩm không yêu cầu daemon-side `code_search`, không cần thêm Revision 8 cho Phase 6; có thể chuyển sang workstream tiếp theo. Nếu sản phẩm yêu cầu, mở plan mới với scope và acceptance riêng thay vì coi Phase 6 hiện tại chưa hoàn tất.
