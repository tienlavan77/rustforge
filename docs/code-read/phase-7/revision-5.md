# Code Read Phase 7 — Revision 5: Final acceptance và handoff

> Ngày: 2026-12-08  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-7/revision-4.md`  
> Trạng thái: **SCOPED LOCAL ACCEPTANCE COMPLETE — PRODUCTION CHƯA CLAIM**

## 1. Kết luận nghiệm thu

Report đã bổ sung local rollout smoke bằng binary mới build từ commit hiện hành:

```text
cargo build --bin forgerust: PASS
binary: target/debug/forgerust
commit: 2d37f94
```

Binary mới đã được chạy qua các boundary thật:

```text
MCP stdio:
  initialize
  tools/list
  live code_search -> code_read
  scoped tools
  EOF shutdown

daemon/bridge:
  code_read/stats
  two independent clients
  restart/cold cache
  malformed/oversized frames
  timeout
  forced termination
  socket cleanup
```

## 2. Evidence cuối cùng

```text
cargo build --bin forgerust                         PASS

cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
4 passed, 0 failed, 0 ignored

cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
1 passed, 0 failed, 0 ignored

code_read_benchmark: 4 passed, 0 failed, 0 ignored
daemon unit: 4 passed, 0 failed, 0 ignored
code_read: 8 passed, 0 failed, 0 ignored
MCP server: 9 passed, 0 failed, 0 ignored
cargo check --all-targets: PASS
cargo fmt --check: PASS
git diff --check: PASS
```

## 3. Final classification

```text
Phase 7 local targeted validation: PASS
Phase 7 bounded benchmark/hard-cap: PASS
Phase 7 local rollout smoke: PASS
Phase 5 MCP stdio regression: PASS
Phase 6 daemon/cross-process regression: PASS
```

Các scope chưa được claim:

```text
watcher/index/graph publication: NOT VERIFIED / OUT OF SCOPE
full repository: NOT CLAIMED
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
HTTP/distributed durability: OUT OF SCOPE
```

## 4. Quyết định đóng Phase 7

Có thể đóng Phase 7 ở scoped local acceptance:

```text
Phase 7 validation: PASS
Phase 7 bounded benchmark: PASS
Phase 7 hard-cap/accounting: PASS
Phase 7 local rollout smoke: PASS
```

Không gọi đây là production acceptance. Local rollout smoke chỉ chứng minh binary mới build có thể chạy qua MCP stdio và daemon/bridge paths trong môi trường test hiện tại.

## 5. Những gì evidence đã chứng minh

### Correctness

```text
Phase 5 MCP code_search -> code_read: PASS
Phase 6 daemon-owned code_read cache: PASS
cross-process shared cache: PASS
project isolation: PASS
restart/cold-cache/current-content: PASS
```

### Bounded cache behavior

```text
hit/miss: PASS
project-key concurrency: PASS
TTL zero: PASS
bounded sweep: PASS
hard-cap/accounting: PASS
oversized rejection without partial entry: PASS
```

### Process/rollout behavior

```text
MCP stdio lifecycle: PASS
daemon bridge lifecycle: PASS
malformed/oversized input: PASS
timeout: PASS
forced termination recovery: PASS
SIGTERM/socket cleanup: PASS
local binary rebuild/reconnect smoke: PASS
```

## 6. Không suy ra từ local acceptance

Không được chuyển các kết quả trên thành:

```text
remote CI PASS
production deployment PASS
production availability/SLO PASS
HTTP PASS
distributed durability PASS
HA PASS
watcher/index/graph publication PASS
full repository PASS
```

Nếu cần các claim trên, phải mở validation/release workstream riêng với evidence tương ứng:

```text
remote CI run + commit/SHA
production deployment record
production workload/baseline/SLO measurement
HTTP acceptance target
distributed/HA test environment
watcher/index/publication end-to-end target
```

## 7. Quy tắc sau khi đóng

Không thêm production code Phase 7 chỉ để tăng số PASS. Mọi thay đổi tương lai ở cache, MCP, daemon hoặc rollout phải chạy lại các targeted gates liên quan.

Tối thiểu khi chạm shared path:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Báo riêng `passed`, `failed`, `ignored`, warnings và limitations. Không dùng benchmark local để thay thế regression test hoặc production monitoring.

## 8. Definition of Done

Phase 7 scoped local acceptance hoàn tất khi:

```text
1. Binary mới build thành công.
2. MCP stdio live flow PASS.
3. Daemon two-client process flow PASS.
4. Benchmark bounded/hard-cap PASS.
5. Phase 5/6 regression PASS.
6. Local rollout smoke PASS.
7. Diagnostics/fixtures không leak source hoặc credentials.
8. Passed/failed/ignored được tách rõ.
9. Remote/production claims không vượt evidence.
10. Watcher/publication/full-suite limitations được ghi rõ.
```

## 9. Handoff

Kết luận cuối theo report:

```text
SCOPED PHASE 7 LOCAL ACCEPTANCE: PASS
LOCAL BENCHMARK/HARD-CAP: PASS
LOCAL ROLLOUT SMOKE: PASS
```

Các trạng thái còn lại:

```text
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
production SLO: NOT CLAIMED
```

Phase 7 có thể được xem là hoàn tất trong scoped local validation/benchmark/rollout smoke. Mọi bước tiếp theo thuộc release/production validation riêng, không phải blocker của scoped Phase 7.
