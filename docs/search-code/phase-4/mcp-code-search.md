# MCP Read-only Code Search — Architecture Decision

Ngày: 2026-12-02

## Audit result

Repository hiện chưa có MCP SDK/transport convention:

- Không có `rmcp` hoặc MCP dependency trong `Cargo.toml`/`Cargo.lock`.
- Không có `src/mcp` server/transport module.
- Không có authentication convention cho MCP transport.
- Không có test harness MCP boundary.

Vì vậy Revision 6 không tự thêm dependency hoặc server giả định.

## Contract khi mở MCP

MCP sẽ là adapter mỏng gọi chung:

```text
MCP code_search -> SearchRequest -> CodeSearchTool -> SearchResponse
CLI/HTTP         -> SearchRequest -> CodeSearchTool -> SearchResponse
```

Adapter tương lai phải:

- validate `project_id`, query, language, path, kind, limits và relation allowlist;
- dùng authentication/authorization convention được chọn cho MCP transport;
- giữ Admin-scoped policy và project isolation;
- không có SQL/ranking/graph resolution riêng;
- không mutate index, filesystem, worker hoặc migration;
- không trả source bytes mặc định;
- giữ checksum/index/graph/resolver/candidate evidence;
- ghi structured metadata đã redact, không log token/secret/source.

## Required implementation gate

Chỉ triển khai khi đã chọn và phê duyệt:

```text
MCP SDK/transport
authentication context mapping
error mapping
request/response serialization
parity test harness
remote CI dependency setup
```

Sau đó tạo `src/mcp/`, `tests/mcp_search.rs` và chạy parity CLI/HTTP/MCP trên cùng fixture.
