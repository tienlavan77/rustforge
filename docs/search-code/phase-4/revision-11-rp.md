# Giai đoạn 4 Revision 11 — Closure/Handoff Maintenance Report

Ngày: 2026-12-02

## Loại revision

R11 là **closure/handoff maintenance**. Không có product requirement, production repro hoặc evidence kỹ thuật mới cho rename graph, tests relation, scale/FULLTEXT, cursor hoặc cache. Không sửa Rust code, migration, dependency hoặc workflow.

MCP hoàn toàn ngoài scope:

```text
MCP: OUT OF SCOPE R11 — kế hoạch riêng của người dùng.
```

Không tạo/sửa `src/mcp`, không thêm MCP dependency/test và không đưa MCP vào acceptance/release decision R11.

## Verified Workstream A

Giữ nguyên evidence đã xác minh:

```text
Live graph modify: PASS
Live graph delete: PASS
Watcher filesystem/index flow: PASS
CLI/HTTP parity: PASS
Candidate/publication/stale policy: PASS
```

Historical remote evidence đúng commit code gần nhất:

```text
commit: d1c0beaa147317b96a0731a12b4a7fa04eadc780
run: 46853065730
conclusion: success
```

R11 chỉ thay documentation, không tạo remote CI run mới.

## Deferred matrix

| Capability | R11 status | Reopen condition |
|---|---|---|
| Rename graph publication | DEFERRED | Requirement/repro + plan riêng |
| Tests relation direction | PASS audit | Schema change cần audit lại |
| Tests relation semantics | DEFERRED | Authoritative publication/version/checksum/RelatedResult contract |
| Scale/FULLTEXT | DEFERRED | SLO + representative workload + query-plan bottleneck |
| Cursor/cache | DEFERRED | Requirement hoặc bounded degradation evidence |
| MCP | OUT OF SCOPE R11 | Kế hoạch riêng của người dùng |
| Per-user membership | DEFERRED | Product requirement/schema + authorization tests |
| Metrics backend | DEFERRED | Application telemetry convention |
| LLM/embedding | Not implemented | Semantic phase riêng được phê duyệt |

Không capability nào được chuyển thành PASS chỉ từ documentation, FK, filesystem event hoặc kế hoạch chưa được duyệt.

## Documentation checks

- `git diff --check`: PASS.
- Không có `src/mcp`.
- Không có `rmcp`/MCP dependency trong Cargo manifests.
- Không có code change ngoài scope R11.

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Scale/FULLTEXT/cursor/cache`: **DEFERRED**.

`MCP`: **OUT OF SCOPE R11**.

`Phase 4 overall`: **PARTIAL theo verified scope**.

Chỉ mở revision/workstream mới khi có product requirement, production reproduction hoặc evidence kỹ thuật tương ứng.

## R11 revalidation

Đã đọc lại bản kế hoạch R11 hiện tại. Không có trigger/repro mới và không có code change ngoài documentation. `git diff --check` vẫn PASS; không tạo remote run mới cho docs-only maintenance.
