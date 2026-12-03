# Giai đoạn 4 Revision 9 — Final Closure/Handoff Report

Ngày: 2026-12-02

## Loại revision

R9 là **closure/handoff documentation**. Không có trigger product/repro mới cho rename graph, tests relation, scale/FULLTEXT, cursor hoặc cache. Không sửa Rust code, migration, dependency hoặc workflow.

MCP hoàn toàn ngoài scope R9:

```text
MCP: OUT OF SCOPE R9 — kế hoạch riêng của người dùng.
```

Không tạo `src/mcp`, không thêm MCP dependency/test và không đưa MCP vào acceptance matrix R9.

## Workstream A verified evidence

Giữ các kết luận đã được runtime xác minh:

```text
Live graph modify: PASS
Live graph delete: PASS
Watcher filesystem/index flow: PASS
CLI/HTTP parity: PASS
Candidate/publication/stale policy: PASS
Remote CI historical evidence: PASS theo commit d1c0beaa...
```

Remote evidence gần nhất:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
```

R9 chỉ sửa documentation, không tạo remote CI run mới.

## Deferred matrix

| Capability | R9 status | Reopen condition |
|---|---|---|
| Rename graph publication | DEFERRED | Requirement/repro + `plan-rename-graph.md` |
| Tests relation direction | PASS audit | Schema thay đổi cần audit lại |
| Tests relation semantics | DEFERRED | Authoritative publication/version/checksum/RelatedResult contract |
| Scale/FULLTEXT | DEFERRED | SLO + representative load + query-plan bottleneck |
| Cursor/cache | DEFERRED | Requirement hoặc bounded degradation evidence |
| Per-user membership | DEFERRED | Product requirement/schema + authorization tests |
| Metrics backend | DEFERRED | Application telemetry convention |
| LLM/embedding | Not implemented | Semantic phase riêng được phê duyệt |
| MCP | OUT OF SCOPE R9 | Kế hoạch riêng của người dùng |

Không có capability deferred nào được chuyển thành PASS chỉ từ documentation/FK/filesystem evidence.

## Documentation checks

- `git diff --check`: PASS.
- Không có `src/mcp`.
- Không có `rmcp`/MCP dependency trong Cargo manifests.
- Working tree không có code change ngoài scope R9.

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R9**.

`Phase 4 overall`: **PARTIAL theo verified scope** nếu bao gồm các capability deferred.
