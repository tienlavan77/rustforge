# ForgeRust MCP CLI Tools — Revision 4
## Hướng dẫn xác minh dedicated A/B stdio exposure và chốt nghiệm thu

> Ngày: 2026-12-05
>
> Nguồn: `docs/mcp-tool/cli/tools/mcp-cli-tools-r3-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION / DEDICATED LIVE EXPOSURE EVIDENCE

## 1. Kết luận Revision 3

R3 đã có nhiều evidence tốt:

```text
migration/disposable MariaDB lifecycle: PASS
project exposure CLI scope: PASS
MCP stdio subprocess tests: PASS — 3 tests
full all-target regression: 237 passed, 0 failed, 2 ignored
HTTP policy/isolation: PASS
stdio snapshot filtering/enforcement path: implemented
registry disabled precedence: PASS theo report
EOF/no-orphan: PASS
```

Nhưng report đồng thời ghi:

```text
Stdio A/B live exposure matrix: chưa có dedicated fixture test riêng
```

Đây là thiếu sót trực tiếp so với acceptance R3 yêu cầu:

```text
A/B isolation fresh PASS;
stdio tools/list lọc đúng project;
stdio tools/call enforce đúng project.
```

Vì vậy không được coi câu `PASS local` trong R3 là đã chứng minh đầy đủ dedicated A/B evidence. Status cần được hạ hoặc ghi chú rõ:

```text
MCP CLI tool exposure / Revision 3: PARTIAL local
```

cho tới khi R4 chạy test chuyên biệt. Full regression PASS không tự động thay thế dedicated A/B matrix.

## 2. Mục tiêu Revision 4

R4 chỉ cần hoàn tất evidence còn thiếu, không mở rộng command hoặc transport:

1. Tạo dedicated disposable fixture cho hai registered projects A/B.
2. Expose tool T cho A và không expose T cho B.
3. Chạy hai ForgeRust MCP stdio processes thật.
4. Xác minh `tools/list` và `tools/call` độc lập cho A/B.
5. Xác minh registry lifecycle precedence và wrong-project rejection.
6. Chạy lại full regression sau test/implementation change.
7. Tạo `mcp-cli-tools-r4-rp.md`.

Không làm:

```text
không dùng HTTP test thay dedicated stdio test;
không gọi full regression thay A/B matrix;
không claim Claude/Codex vendor smoke từ ForgeRust subprocess;
không sửa global client settings;
không mở thêm arbitrary shell/filesystem/network handler;
không đánh dấu test thiếu thành ignored;
không copy số 237 pass cũ nếu có thay đổi.
```

## 3. Dedicated A/B fixture

Tạo fixture an toàn, disposable và deterministic:

```text
registered project A với id A;
registered project B với id B;
registry tool T = tool enabled hợp lệ, ưu tiên `skills_discover`;
project A có exposure row cho T;
project B không có exposure row cho T;
```

Dùng unique project/schema per test run nếu cần. Không dùng production data và không ghi credentials vào output.

Kiểm tra trước khi spawn:

```text
`mcp project tools add` cho A thành công;
`mcp project tools list --project-id A` có T;
`mcp project tools list --project-id B` không có T;
add lại A idempotent;
remove A không thay đổi B;
```

Nếu implementation mặc định expose mọi global-enabled tool, phải kiểm tra policy thực tế và sửa test expectation/documentation cho đúng. Không được đồng thời mô tả explicit exposure và test theo default-open behavior.

## 4. Dedicated stdio test matrix

Test phải khởi động server thật bằng bound project ID, không gọi trực tiếp internal handler:

```text
process A: `forgerust mcp-server --project-id A`
process B: `forgerust mcp-server --project-id B`
```

Gửi JSON-RPC qua stdin và đọc stdout:

```text
initialize;
notifications/initialized;
tools/list;
tools/call skills_discover;
close stdin;
wait bounded;
assert child exited;
assert no orphan.
```

Expected:

```text
A/tools/list có T;
A/tools/call T được xử lý khi capability và registry status cho phép;
B/tools/list không có T;
B/tools/call T bị reject bounded (`tool_not_allowed` hoặc `tool_not_found`);
```

Ghi nhận thêm:

```text
stdout không có diagnostic text;
stderr không làm hỏng JSON-RPC;
process binding không đổi sau request;
argument chứa project B gửi vào process A bị reject hoặc bỏ qua theo contract an toàn;
```

Đây là evidence bắt buộc cho R4. Unit test snapshot hoặc HTTP test không thay thế được.

## 5. Lifecycle và policy precedence

Trong cùng dedicated fixture, kiểm tra:

```text
registry disable T sau exposure -> A/B không call được T;
remove exposure A -> session mới của A không thấy T;
B vẫn giữ nguyên trạng thái không expose;
exposure của A không mutate policy B;
project không tồn tại bị reject;
wrong root/id hoặc project override bị reject;
```

Refresh contract của implementation hiện tại là:

```text
exposure policy được đọc khi stdio process khởi động;
session đang chạy không tự refresh;
restart MCP process để thấy exposure change.
```

Test phải ghi đúng contract này. Không claim `notifications/tools/list_changed` nếu chưa có dedicated evidence.

## 6. Regression sau R4

Nếu chỉ thêm test không sửa runtime, vẫn phải chạy fresh targeted và full relevant regression:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_project_scope --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_lifecycle --no-fail-fast -- --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
git diff --check
git status --short
git rev-parse HEAD
```

Nếu tạo target riêng cho dedicated matrix, thêm target chính xác vào report và command validation. Không ghi `237 passed` cũ khi R4 đã thay đổi test/runtime.

Report phải tách:

```text
fresh dedicated A/B stdio tests;
inherited R3 evidence;
HTTP parity;
passed/failed/ignored/blocked/not-run;
MariaDB fixture status;
Claude/Codex vendor smoke status;
```

Nếu còn test failed hoặc fixture blocked:

```text
MCP CLI tool exposure / Revision 4: PARTIAL local
```

## 7. Vendor client boundary

R4 không cần mở rộng Claude/Codex smoke nếu binary/headless mode vẫn unavailable. Giữ rõ:

```text
ForgeRust stdio A/B subprocess: PASS/FAIL theo dedicated test;
Claude actual vendor smoke: NOT AVAILABLE / NOT RUN;
Codex actual vendor smoke: NOT AVAILABLE / NOT RUN hoặc UNSUPPORTED;
client allow/deny: UNSUPPORTED / NOT VERIFIED.
```

Nếu vendor smoke được chạy an toàn, phải dùng project-local settings thật và chứng minh client nhận tool vừa expose. Không sửa global settings.

## 8. Report Revision 4

Tạo:

```text
docs/mcp-tool/cli/tools/mcp-cli-tools-r4-rp.md
```

Bắt buộc có:

```text
R3 confirmation và discrepancy về dedicated A/B;
fixture A/B setup đã redacted;
exposure list trước/sau;
stdio tools/list matrix;
stdio tools/call matrix;
registry disable/remove precedence;
wrong-project rejection;
EOF/no-orphan;
refresh/session restart contract;
full regression mới;
passed/failed/ignored/blocked/not-run;
vendor smoke boundary;
working tree/HEAD;
remote exact-SHA CI.
```

Không ghi database URL, password, token, Authorization header, private key, raw skill content hoặc sensitive absolute path.

## 9. Acceptance Revision 4

Chỉ kết luận:

```text
MCP CLI tool exposure / Revision 4: PASS local
```

khi:

```text
dedicated A/B stdio exposure test PASS;
A tools/list có tool được expose;
B tools/list không có tool đó;
A call thành công hoặc policy cho phép;
B call bị reject;
registry disable vẫn thắng exposure;
remove/restart contract PASS;
wrong-project override bị reject;
EOF/no orphan PASS;
full relevant regression mới có 0 failed;
git diff --check PASS;
vendor boundary ghi trung thực.
```

Nếu chỉ có full regression PASS nhưng dedicated A/B stdio matrix chưa chạy, status vẫn là:

```text
MCP CLI tool exposure / Revision 4: PARTIAL local
```

Mục tiêu nghiệm thu là Agent CLI/MCP stdio process thật sự thấy và gọi đúng tool theo project policy, không chỉ chứng minh policy row hoặc HTTP path tồn tại.
