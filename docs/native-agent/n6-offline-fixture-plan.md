# N6 Offline Fixture Plan
# Kế hoạch fixture offline N6

## Mục tiêu / Goal

Chạy route /api/admin/agents/{id}/invoke qua router, authentication, MariaDB, project binding, NativeBridge, MCP/FileService và Anthropic Messages loopback mà không dùng API key thật.

## Agent chuẩn bị / Agent-owned preparation

Agent trong workspace phải tự:

1. Đọc tài liệu này qua file_read trước khi bắt đầu.
2. Tạo project disposable active trong schema test.
3. Nạp agent profile fixture với gateway/model/secret sentinel.
4. Dựng loopback SSE fixture gồm text delta + tool_use ở lượt một và tool_result correlation + end_turn ở lượt hai.
5. Ghi request counter chỉ gồm số lượng, status và header names đã redact.
6. Gọi route thật bằng Admin principal test.
7. Kiểm tra tool_use_id/tool_result, project scope, overlay state và response redaction.
8. Chạy rejection: project thiếu, inactive, actor không hợp lệ, profile disabled, invalid gateway.
9. Ngắt client khi provider đang chờ và gọi shutdown drain.
10. Xác nhận không còn resource disposable ngoài ownership và không có runtime execution row.

## Cấu trúc tạm / Temporary layout

Toàn bộ runtime fixture nằm dưới .forgerust/tmp/n6/:

- manifest.json: metadata fixture, không chứa secret.
- project-root/: root disposable FileService.
- provider/: loopback SSE và request counter.
- evidence/: kết quả đã redact.
- target/: Cargo target riêng.

## Lệnh targeted dự kiến / Targeted commands

```bash
CARGO_TARGET_DIR=.forgerust/tmp/n6/target cargo test --test native_invoke_project_integration --no-fail-fast -- --test-threads=1 --nocapture
CARGO_TARGET_DIR=.forgerust/tmp/n6/target cargo test --lib modules::agent_profiles::binding --no-fail-fast -- --test-threads=1
```

Không chạy provider live trong N6 offline. Không ghi JWT, API key, raw prompt hoặc raw transcript vào .forgerust/tmp, log hay report.

## Cách gọi route / Route invocation

Agent gửi request với project_id selector và chỉ dẫn đọc kế hoạch:

```bash
curl -X POST http://localhost:3300/api/admin/agents/<AGENT_ID>/invoke \
  -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"project_id":<PROJECT_ID>,"message":"Đọc docs/native-agent/n6-offline-fixture-plan.md qua file_read, thực hiện đúng kế hoạch N6, rồi trả evidence đã redact."}'
```

project_id chỉ là selector; server phải load project active và tạo binding. Agent không được tự chọn endpoint, secret, protocol hoặc filesystem root. Nếu không đọc được kế hoạch, agent phải dừng fail-closed.

## Phân công / Ownership

- Agent/Coder: viết và chạy harness, fixture SSE, assertions, cleanup và report.
- ForgeRust server: authentication, project binding, NativeBridge, MCP/FileService và lifecycle.
- Môi trường: chỉ cung cấp MariaDB disposable DATABASE_URL và quyền schema test.
- Owner: chỉ cung cấp provider credential nếu chuyển sang live acceptance.
