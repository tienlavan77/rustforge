# ForgeRust MCP CLI Tools — Revision 5
## Hướng dẫn nghiệm thu cuối local và chốt maintenance boundary

> Ngày: 2026-12-06
>
> Nguồn: `docs/mcp-tool/cli/tools/mcp-cli-tools-r4-rp.md`.
>
> Trạng thái: READY FOR FINAL LOCAL ACCEPTANCE / MAINTENANCE BOUNDARY

## 1. Kết luận Revision 4

R4 đã bổ sung đúng evidence còn thiếu của R3:

```text
dedicated A/B stdio exposure test: PASS
A tools/list có skills_discover: PASS
B tools/list không có skills_discover: PASS
A tools/call skills_discover: PASS
B tools/call: tool_not_allowed PASS
A/B policy độc lập: PASS
EOF child A/B: PASS
registry/capability policy: enforcement boundary PASS
wrong-project override: reject/immutable binding PASS
full regression: 238 passed, 0 failed, 2 ignored
cargo fmt --check: PASS
cargo check --all-targets: PASS
git diff --check: PASS
```

Report R4 ghi rõ:

```text
Claude/Codex actual vendor smoke: NOT AVAILABLE / NOT RUN
client allow/deny: UNSUPPORTED / NOT VERIFIED
```

Hai mục này không phải blocker của local ForgeRust MCP tool-exposure implementation, miễn là không claim vendor compatibility.

## 2. Có thể nghiệm thu chưa?

**Có thể nghiệm thu local Revision 4 là PASS.**

Kết luận được phép:

```text
MCP CLI tool exposure / Revision 4: PASS local — implementation complete
```

Căn cứ:

```text
persistent project exposure đã được đọc/ghi thật;
A/B dedicated stdio matrix đã chạy;
tools/list và tools/call đều enforce exposure;
registry policy vẫn thắng project exposure;
EOF/no-orphan PASS;
full regression mới có 0 failed;
client/vendor boundary được ghi trung thực.
```

Không được mở rộng thành:

```text
Claude Code runtime compatibility: PASS
Codex project-local runtime compatibility: PASS
client-side allow/deny: PASS
production/remote HTTP integration: PASS
```

## 3. Kiểm tra closure trước khi đóng R4

Nếu workflow yêu cầu một lần xác nhận cuối, chạy lại:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu rerun có số khác, report phải cập nhật theo output mới. Không giữ số `238 passed` cũ nếu code/test thay đổi.

Hai ignored tests phải tiếp tục có lý do cụ thể trong source/output và không được che failure của exposure hoặc stdio lifecycle.

## 4. Phạm vi đã hoàn tất

Local feature được coi là hoàn tất khi giữ được các behavior sau:

```text
mcp project tools list/add/remove có project scope;
add chỉ nhận tool registry enabled;
project exposure không tự publish/enable global tool;
A và B không leak exposure/context;
stdio process đọc policy khi khởi động;
tools/list lọc theo bound project;
tools/call enforce cùng policy;
registry disabled/draining policy vẫn có precedence;
request không override project binding;
remove exposure không disable global tool;
restart process là refresh contract;
EOF graceful, stdout protocol-only, no orphan;
full relevant regression không failed.
```

HTTP/Streamable HTTP không phải acceptance boundary của local Claude/Codex stdio settings. Vendor client smoke vẫn là boundary riêng.

## 5. Vendor boundary cần giữ nguyên

Trong release/usage documentation, ghi chính xác:

```text
ForgeRust stdio project exposure: PASS local
Claude actual vendor smoke: NOT AVAILABLE / NOT RUN
Codex actual vendor smoke: NOT AVAILABLE / NOT RUN
Client-side tool allow/deny: UNSUPPORTED / NOT VERIFIED
```

Nếu sau này môi trường cung cấp Claude/Codex headless smoke và muốn kiểm tra, đó là một client-capability verification change riêng. Không mở revision mới chỉ để lặp lại trạng thái unavailable.

## 6. Report closure

Nếu cần report closure riêng, tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-r5-rp.md
```

Nội dung chỉ cần xác nhận:

```text
R4 dedicated A/B evidence: PASS
full regression: 238 passed, 0 failed, 2 ignored
vendor smoke: NOT AVAILABLE / NOT RUN
client filtering: UNSUPPORTED / NOT VERIFIED
status: PASS local — implementation complete
```

Không tạo thêm yêu cầu kỹ thuật mới chỉ vì report closure.

## 7. Khi nào phải mở revision mới

Chỉ mở revision tiếp theo nếu có thay đổi thực tế:

```text
project exposure regression;
stdio tools/list/tools/call regression;
policy or authorization bug;
registry lifecycle precedence regression;
EOF/no-orphan regression;
MariaDB fixture/full regression failure;
config/schema/client capability change;
security finding.
```

Không mở revision mới chỉ để:

```text
lặp lại vendor smoke unavailable;
lặp lại client filtering unsupported;
đợi production/remote HTTP deployment;
đổi nhãn sau khi local evidence đã đủ PASS.
```

## 8. Kết luận nghiệm thu

Với evidence trong R4 report:

```text
MCP CLI tool exposure / Revision 4: PASS local — implementation complete
```

Feature chuyển sang maintenance mode. Từ thời điểm này chỉ sửa khi có bug, security issue, schema/client capability change hoặc regression mới.
