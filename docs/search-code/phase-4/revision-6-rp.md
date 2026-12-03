# Giai đoạn 4 Revision 6 — MCP Scope Decision Report

Ngày: 2026-12-02

## Quyết định

R6 đã audit repository để xác định có thể triển khai MCP read-only adapter hay chưa. Repository chưa có MCP SDK/transport convention, không có `rmcp`, MCP server module hoặc MCP authentication/test harness.

Theo kế hoạch R6, không thêm dependency hoặc server giả định. R6 thực hiện architecture/contract decision và giữ bounded CodeSearchTool làm source of truth.

## Đã kiểm tra

- `Cargo.toml`/`Cargo.lock`: không có MCP SDK.
- `src/`: không có MCP transport/module.
- `tests/`: không có MCP boundary harness.
- Search domain hiện có trong `src/modules/tools/code_search.rs`, có thể tái sử dụng khi transport được chọn.

Tài liệu contract: [mcp-code-search.md](mcp-code-search.md).

## Trạng thái capability

| Capability | Status | Evidence |
|---|---|---|
| Workstream A live modify | PASS | R3/R4 worker E2E |
| Workstream A live delete | PASS | R3/R4 worker E2E |
| Remote CI R4 SHA | PASS historical | Run 46853065730, SHA d1c0bea |
| MCP read-only code_search | DEFERRED/NOT IMPLEMENTED | Chưa có SDK, transport, auth convention |
| CLI/HTTP parity | PASS | Existing domain parity |
| Rename graph publication | DEFERRED | Chưa có requirement/atomic contract |
| Tests relation semantics | DEFERRED | Chưa có publication/version/checksum contract |
| Scale/FULLTEXT | DEFERRED | Chưa có bottleneck evidence |
| LLM/embedding | Not implemented | Ngoài scope |

## Required trigger để mở MCP

Cần product/architecture decision cho:

```text
MCP SDK/transport
MCP authentication context
Admin/project authorization mapping
error/timeout mapping
serialization contract
parity/security test harness
```

Sau quyết định đó mới thêm adapter, test và remote CI run cùng commit. Không dùng `project_id` đơn lẻ làm authorization.

## Validation

R6 không sửa Rust code vì thiếu transport convention; các regression đã có từ R5 vẫn là evidence. Không tạo `src/mcp` giả và không thêm dependency speculative.

## Release decision

`Phase 4 Workstream A modify/delete`: **PASS theo verified scope**.

`MCP read-only adapter`: **DEFERRED/NOT IMPLEMENTED — thiếu SDK/transport/auth convention**.

`Rename graph publication`: **DEFERRED**.

`Tests relation semantics`: **DEFERRED**.

`Phase 4 overall`: **PARTIAL theo verified scope**.
