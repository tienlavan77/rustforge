# ForgeRust MCP Tool — Phase 2 / Revision 10 Report

**Ngày / Date:** 2026-12-04  
**Trạng thái / Status:** PARTIAL local; Phase 1 regression baseline PASS; Remote exact-SHA CI: NOT RUN

## Đã triển khai trong R10

- Tách `McpServerState` khỏi `Session`; `run_stdio` bootstrap một `ToolRegistry` theo server lifetime và truyền state vào request handling.
- Session giữ project context/snapshot riêng, có notification queue bounded bằng `VecDeque`, client `listChanged` flag và API refresh snapshot explicit.
- Thêm state facade cho trusted admin publish/event path và explicit session refresh.
- `tools/call` tiếp tục lookup definition từ live state, kiểm tra snapshot/status và dispatch bằng `ToolHandler`; không dùng hard-code name list làm nguồn dispatch.
- Registry đã có event drain, safe list-changed notification frame, active invocation guard và admin boundary từ R9.
- Thêm test xác nhận state ownership/snapshot refresh API không đổi project context.

## Validation đã chạy

```text
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo test --lib modules::mcp --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio -- --test-threads=1
cargo test --test skill_load --test skill_source --test skills_agent_workflow --test skills_agent --test skills_cli --test skill_search --no-fail-fast -- --test-threads=1
```

Kết quả targeted tests: **PASS**, gồm 11 MCP library tests và 2 MCP stdio integration tests. `git diff --check`: PASS.

Full `cargo test --all-targets` đã PASS ở R9 trước khi R10 state refactor; R10 chưa chạy lại toàn bộ suite sau các thay đổi state. Vì vậy không nâng claim full regression R10 lên PASS mới.

## Acceptance matrix

| Hạng mục R10 | Kết quả |
|---|---|
| Registry bootstrap một lần theo server state | PASS code/unit |
| `tools/call` dùng live `ToolHandler` | PASS targeted |
| Trusted admin boundary | PASS registry tests |
| Registry event/revision semantics | PASS registry tests |
| Session notification queue model | PARTIAL: queue/API có, live mutation delivery chưa hoàn tất |
| `notifications/tools/list_changed` stdio flush | NOT IMPLEMENTED production path |
| Explicit snapshot refresh API | PASS unit/API |
| Stale snapshot typed behavior | NOT IMPLEMENTED |
| Concurrent production drain harness | NOT IMPLEMENTED; unit guard vẫn PASS |
| Project/global/checksum/revision regression | PASS targeted |
| HTTP/Streamable HTTP/Agent SDK | DEFERRED Phase 3 |

R10 chưa đạt PASS vì admin mutation chưa được expose qua một operator runtime harness gọi live state trong stdio process; event queue chưa được flush thực tế trước response kế tiếp; snapshot refresh chưa có stale policy/error production; concurrent drain mới có unit-level guard, chưa có barrier/channel production harness.

## Known limitations

- `ToolRegistryAdmin` vẫn là internal boundary; persistent CLI/admin API deferred Phase 4.
- Notification queue/frame builder đã có nhưng chưa có live subscriber wiring và stdio ordering test.
- Session snapshot policy mới có refresh API; chưa có `ToolSnapshotStale` enforcement.
- Chưa có concurrent in-flight stdio drain test với handler barrier.
- Remote exact-SHA CI: **NOT RUN**.
- Working tree: **DIRTY**; release commit: **NOT AVAILABLE**.
- Vendor Agent CLI: **NOT AVAILABLE/NOT RUN**.
- HTTP/SDK: deferred Phase 3; full capability/admin policy: deferred Phase 4.

## Release evidence

```text
HEAD: edbc75b4829c436c5b63e8c129c0bbf39096b010
Working tree: DIRTY
Release commit: NOT AVAILABLE
Remote exact-SHA CI: NOT RUN
```

Không commit, push hoặc trigger remote CI trong R10.

## Bước tiếp theo

1. Nối `RegistryEvent` vào live session subscriber và flush notification JSON-RPC trước response kế tiếp.
2. Hoàn tất operator fixture gọi mutation live rồi kiểm tra `tools/list` trước/sau refresh.
3. Thêm `ToolSnapshotStale`/refresh policy rõ ràng cho `tools/call`.
4. Thêm concurrent barrier drain harness: call cũ hoàn tất, call mới nhận `tool_draining`, remove chỉ sau active count về zero.
5. Chạy lại toàn bộ `cargo test --all-targets` sau khi các phần trên hoàn tất.

## Kết luận

Phase 1 skill workflow và isolation vẫn **PASS local**. R10 đã tiến thêm server-state ownership, explicit refresh API và ToolHandler live lookup, nhưng notification delivery, stale enforcement và concurrent production drain còn thiếu. Trạng thái chính xác: **MCP Phase 2 / Revision 10: PARTIAL local**.
