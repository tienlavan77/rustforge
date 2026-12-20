# Agent ACP — Phase 1, Revision 12: Đóng Claude discovery và hoàn tất acceptance còn lại

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 11. Trạng thái hiện tại: **PARTIAL**. Revision 10 đã đạt Codex live và Remote CI exact SHA `07cb042`; Revision 11 đã thêm Claude fail-closed, PTY Ctrl-C và detached containment matrix. Revision 12 tập trung vào các gap còn lại: Claude upstream contract/live, external MCP/config discovery, host-wide descendant accounting và việc xác nhận source SHA mới nếu có thay đổi. Không chuyển các gate này sang Phase 2.

## 1. Evidence phải giữ nguyên

Không được hạ hoặc trộn các kết quả sau:

- Codex runner/broker, `file_read`, stream, `end_turn`, cancel và cleanup: **PASS trong profile đã kiểm thử**.
- Remote CI exact SHA `07cb04276cd5d7a075012bbf2f44765addbefea8`: ba workflow required **SUCCESS**.
- Claude Code `2.1.314` thấp hơn minimum reference `2.1.328`: **unsupported_version/BLOCKED trước spawn**.
- Claude forged-marker denial: **PASS**.
- PTY Ctrl-C và detached matrix: **PASS local trong phạm vi run**, không phải host-wide reap/cgroup assurance.
- Claude setting-source/MCP/hooks/plugins discovery: **NOT VERIFIED/BLOCKED**.
- Host UI approval: chưa phải gate được thay bằng ACP permission.

Phase 1 tiếp tục:

```text
PARTIAL
```

Remote CI của SHA cũ không xác nhận source mới. Nếu chỉ sửa tài liệu, ghi `docs-only`; nếu sửa source/test/workflow, phải có exact SHA/run mới.

## 2. P0 — Tách Claude contract khỏi Codex contract

Tạo boundary adapter-specific, không sao chép assumption Codex:

```text
AdapterContract
  ├── version_probe
  ├── initialize/session_new
  ├── MCP declaration
  ├── setting-source policy
  ├── permission/tool-call correlation
  ├── cancel mapping
  └── cleanup evidence
```

Mỗi backend cần builder và validator riêng. Chỉ chia sẻ `AgentRunner` khi capability evidence chứng minh runner áp dụng được cho cả hai; không chia sẻ mặc định về config, hooks, plugins, MCP discovery hoặc permission.

Claude admission phải:

1. Chạy executable thật với env sạch, stdout bounded và timeout bounded.
2. Parse version an toàn, không log stderr/path/credential.
3. Từ chối trước runner/MCP/prompt nếu thấp hơn `2.1.328`.
4. Không cho marker môi trường hoặc prompt override version/capability.
5. Chỉ mở live profile khi có upstream package/source revision, auth consent, runner capability và discovery policy.

Nếu binary vẫn là `2.1.314`, chỉ bổ sung negative tests và giữ:

```text
Claude = unsupported_version / BLOCKED
```

Không tự upgrade binary global để làm xanh test.

## 3. P0 — Kiểm chứng external MCP/config discovery

Ẩn home/project bằng namespace chỉ chứng minh filesystem mount boundary. Nó không chứng minh adapter không đọc hoặc merge cấu hình theo đường riêng. Cần source contract và fixture upstream riêng cho Claude.

### 3.1 Lập policy allowlist

Liệt kê rõ trạng thái cho từng nguồn:

- user settings;
- project/local settings;
- managed policy;
- environment;
- argv/flags;
- hooks/plugins;
- built-in MCP;
- external/project MCP;
- adapter-generated/inherited config.

ForgeRust profile chỉ cho:

```text
servers = [forgerust]
```

`direct_text_only` mới được `servers=[]`; không dùng MCP rỗng làm fallback cho read-only/staged profile.

### 3.2 Canary test an toàn

Dùng canary vô hại để kiểm tra cả declaration host và behavior adapter:

- canary user MCP không được khởi chạy;
- canary project MCP không được khởi chạy;
- canary hook/plugin không được thực thi;
- adapter không được thêm/bớt/sửa server `forgerust`;
- `tools/list` đúng registry snapshot;
- endpoint/token/session phải là bound host state;
- project/workspace/transaction override bị reject;
- MCP EOF/bridge failure không fallback sang MCP rỗng.

Canary không được chứa executable tùy ý, source, secret hay raw prompt. Log chỉ ghi event bounded (`started`, `denied`, `not_seen`, `cleanup_completed`). Không ghi raw config, token hoặc adapter stderr.

Nếu Claude upstream vẫn mặc định merge user/project/local settings hoặc không có cơ chế cưỡng chế discovery denial, profile live phải `BLOCKED`. Không biến namespace marker thành evidence discovery PASS.

## 4. P0 — Hoàn thiện Ctrl-C và descendant evidence

Giữ các kết quả PTY Revision 11, nhưng bổ sung phân loại chính xác:

```text
ctrl_c_received
cancel_requested
adapter_cancel_acknowledged
leader_exited
descendants_observed
descendants_contained
descendants_reaped
pipes_closed
broker_closed
mcp_closed
scratch_cleaned
```

Không gọi `kill`, drop future hoặc process-group leader exit là `descendants_reaped`. Nếu PID namespace chỉ chứng minh descendant không còn hoạt động trong namespace, ghi đúng phạm vi đó; không claim host-wide cgroup/subreaper.

Fixture descendant nên thử:

- child gọi `setsid`;
- giữ stdout/stderr mở;
- chạy vượt timeout;
- ghi scratch và thử path ngoài namespace;
- kết thúc qua success, error, timeout, cancel và caller-abort.

Production cleanup phải có bounded await path. `Drop` chỉ là best-effort signal/close khi caller abort, không phải synchronous reap hoặc rollback transaction.

## 5. P1 — Claude live chỉ khi đủ điều kiện

Chỉ chạy prompt thật khi đồng thời đạt version, contract, auth consent, runner và discovery policy. Tách hai lượt:

### Completion + `file_read`

- `initialize` và `session/new` thành công;
- MCP readiness trước prompt;
- đúng một server `forgerust`, đúng catalog;
- model đọc fixture qua `file_read` với path/range;
- tối thiểu hai text delta trong khi turn còn mở;
- chỉ `end_turn` là completion success;
- checksum/marker chứng minh tool đọc đúng fixture, không đặt marker trong prompt;
- không lưu raw transcript.

### Cancel

- chạy lượt riêng;
- chờ delta đầu tiên;
- gửi Ctrl-C thật hoặc cancel contract đã được chứng minh;
- ghi riêng acknowledgement và cleanup fallback;
- xác nhận không có implicit overlay commit.

Nếu version không đạt, không chạy các bước trên; ghi `unsupported_version/BLOCKED`.

## 6. Files và test dự kiến

### Production

- `src/cli/commands/agent_contract.rs`: Claude version/contract/discovery fail-closed;
- `src/cli/commands/agent.rs`: backend-specific lifecycle, permission correlation, Ctrl-C và status mapping;
- `src/cli/commands/agent_runner.rs`: capability scope, containment và cleanup outcomes;
- `src/cli/commands/agent_broker.py`: route allowlist, header/body limits và credential isolation;
- `src/cli/commands/agent_namespace.py`: canary, descendant và namespace probes;
- `src/modules/mcp/agent_session.rs`: exact declaration, catalog/readiness và session binding.

### Tests

- `tests/agent_claude_contract.rs`: version, forged marker, setting-source và no-spawn;
- `tests/agent_runner_live.rs`: PTY Ctrl-C và detached descendant matrix;
- `tests/agent_mcp.rs`: user/project/external MCP canary denial và cross-session binding;
- `tests/agent_acp.rs`: profile fail-closed, permission/tool-call correlation và no fallback MCP;
- nếu upstream Claude cần binary/auth thật, đặt test `#[ignore]` và chạy opt-in riêng; không xóa ignore để CI xanh.

## 7. Validation và report

Chạy tuần tự trên source cuối:

```text
cargo fmt --all
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test file_read -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

`cargo fmt --all` có thể sửa source; `cargo fmt --all --check` là gate xác nhận toàn workspace. Không dùng format pass để thay compile/test pass.

Report phải tách:

- Codex evidence đã đạt;
- Claude version/contract/live;
- external MCP/config discovery;
- PTY Ctrl-C;
- descendant containment/reap scope;
- local validation passed/failed/ignored;
- Remote CI exact SHA;
- host UI approval và các phần out-of-scope.

Nếu source thay đổi sau `07cb042`, commit/push theo authorization và chạy Remote CI trên exact SHA mới. Không dùng run cũ làm evidence source mới.

## 8. Definition of Done

Revision 12 chỉ đóng được gap tương ứng khi:

1. Claude version/contract được verify riêng hoặc bị chặn đúng trước spawn.
2. MCP/config discovery của Claude có evidence upstream/runner đủ mạnh, hoặc profile live giữ blocked.
3. User/project/external MCP, hooks và plugins không thể bypass đúng catalog trong phạm vi đã công bố.
4. Ctrl-C và cleanup được phân biệt với future cancel, leader kill và descendant reap.
5. Host-wide claims không vượt evidence containment thực tế.
6. Không có host network, arbitrary credential mount, prompt endpoint hoặc marker bypass.
7. `edit_commit` vẫn chỉ host approval-gated.
8. Local checks và Remote CI đều gắn exact source SHA.
9. Thiếu Claude/discovery gate thì Phase 1 vẫn `PARTIAL`.

Kết quả hợp lệ khi chưa đủ điều kiện là `unsupported_version`, `BLOCKED` hoặc `NOT VERIFIED`; không thêm bypass để làm checklist xanh.
