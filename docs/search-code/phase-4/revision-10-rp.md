# Giai đoạn 4 Revision 10 — Final Closure/Handoff Report

Ngày: 2026-12-02

## Loại revision

R10 là **final closure/handoff documentation** theo verified scope. Không có requirement/repro mới cho rename graph, tests relation, scale/FULLTEXT, cursor hoặc cache. Không sửa Rust code, migration, dependency hoặc workflow.

MCP hoàn toàn ngoài scope:

```text
MCP: OUT OF SCOPE R10 — kế hoạch riêng của người dùng.
```

Không tạo/sửa `src/mcp`, không thêm MCP dependency/test và không đưa MCP vào acceptance/release decision R10.

## Verified Workstream A

```text
Live graph modify: PASS
Live graph delete: PASS
Watcher filesystem/index flow: PASS
CLI/HTTP parity: PASS
Candidate/publication/stale policy: PASS
```

Evidence remote historical đúng commit code gần nhất:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
```

R10 chỉ sửa documentation, không tạo remote CI run mới.

## Deferred matrix

| Capability | R10 status | Reopen condition |
|---|---|---|
| Rename graph publication | DEFERRED | Requirement/repro + `plan-rename-graph.md` |
| Tests relation direction | PASS audit | Schema change cần audit lại |
| Tests relation semantics | DEFERRED | Authoritative publication/version/checksum/RelatedResult contract |
| Scale/FULLTEXT | DEFERRED | SLO + representative workload + query-plan bottleneck |
| Cursor/cache | DEFERRED | Requirement hoặc bounded degradation evidence |
| MCP | OUT OF SCOPE R10 | Kế hoạch riêng của người dùng |
| Per-user membership | DEFERRED | Product requirement/schema + authorization tests |
| Metrics backend | DEFERRED | Application telemetry convention |
| LLM/embedding | Not implemented | Semantic phase riêng được phê duyệt |

Không capability nào được chuyển thành PASS chỉ từ documentation, FK, filesystem rename hoặc kế hoạch chưa được duyệt.

## Documentation checks

- `git diff --check`: PASS.
- Không có `src/mcp`.
- Không có `rmcp`/MCP dependency trong Cargo manifests.
- Không có code change ngoài scope R10.

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R10**.

`Phase 4 overall`: **PARTIAL theo verified scope**.

Sau R10 chỉ mở revision/workstream mới khi có product requirement, production reproduction hoặc evidence kỹ thuật tương ứng.
