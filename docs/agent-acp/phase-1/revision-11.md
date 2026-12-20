# Agent ACP — Phase 1, Revision 11: Đóng các gate còn lại sau Codex và Remote CI

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 10. Trạng thái đầu vào: **PARTIAL**. Revision 10 đã có Linux namespace runner, gateway/MCP broker, Codex live completion/stream/file_read/cancel và Remote CI exact SHA `07cb042`. Revision 11 không lặp lại các bằng chứng đó; tập trung vào các gap còn mở của chính Phase 1: Claude contract/live, external MCP/config discovery, OS Ctrl-C và exhaustive descendant accounting. Không chuyển các gate này sang Phase 2.

## 1. Trạng thái đầu vào cần giữ nguyên

Đã có evidence local/remote sau:

- Codex ACP upstream 2.13.0 với native package Codex 0.172.0 chạy qua `AgentRunner` Linux namespace;
- Codex live `initialize → session/new → MCP readiness → file_read → stream/end_turn` PASS trong trusted host profile;
- Codex cancel có `cancel_requested=true`, `adapter_cancel_acknowledged=true`, kết quả `cancelled`;
- broker giữ credential host-side, adapter không mở host network trực tiếp;
- local full regression Revision 10: `413 passed / 0 failed / 2 ignored`;
- Remote CI exact code/config SHA `07cb04276cd5d7a075012bbf2f44765addbefea8`: ba workflow required đều SUCCESS;
- Remote ignored live test không phải remote live PASS vì CI không có provider credential/consent.

Không được suy ra từ các bằng chứng trên rằng Claude tương thích, adapter không tự discovery MCP, OS Ctrl-C đã được nghiệm thu hoặc mọi detached descendant đã được thu hồi.

Phase 1 hiện vẫn:

```text
PARTIAL
```

## 2. Gap còn lại và mục tiêu Revision 11

| Gap | Trạng thái report | Mục tiêu Revision 11 |
| --- | --- | --- |
| Claude ACP/Claude Code contract riêng | `NOT VERIFIED/BLOCKED` vì Claude Code 2.1.314 < 2.1.328 | Xác minh version trước spawn; nếu chưa đạt thì giữ blocked; chỉ chạy live khi operator có binary/profile hợp lệ |
| External/user/project MCP discovery | `NOT VERIFIED` | Test riêng từng nguồn config, setting source, hook/plugin và server merge; fail closed nếu không cưỡng chế được |
| OS Ctrl-C qua CLI/PTY | `NOT VERIFIED` | Chứng minh tín hiệu người dùng đi đúng run và cleanup bounded; không gọi future cancel thay cho Ctrl-C |
| Exhaustive detached descendant accounting | `PARTIAL/NOT VERIFIED` | Mở rộng evidence runner cho child tách session/process group; phân biệt process-group kill, reap và containment |
| Host UI approval | Ngoài operational runner gate | Không giả lập bằng ACP permission; chỉ ghi out-of-scope hoặc thiết kế seam, không dùng để claim Phase 1 live complete |

## 3. P0 — Claude version và contract fail-closed

Trước khi spawn Claude adapter:

1. Đọc version output bounded, timeout bounded, không log path/secret/stderr thô.
2. So sánh với minimum version của Claude ACP reference đang dùng.
3. Nếu Claude Code `2.1.314` vẫn thấp hơn minimum `2.1.328`, trả `unsupported_version` trước khi mở runner, MCP hoặc gửi prompt.
4. Không tự upgrade binary global, không bỏ version guard và không dùng Codex evidence để thay thế.
5. Chỉ sau khi version đạt mới xác minh Claude ACP source/revision, wire contract và runner capability.

Nên tách các thành phần sau khỏi Codex-specific code:

```text
AdapterContract
  ├── backend/version validation
  ├── initialize/session contract
  ├── MCP declaration builder
  ├── permission behavior
  ├── cancel notification/event mapping
  └── cleanup evidence mapping
```

Codex và Claude có builder/validator riêng. Có thể dùng chung `AgentRunner` nếu capability evidence chứng minh được, nhưng không dùng chung assumption về config, setting source, permission hay MCP discovery.

## 4. P0 — Kiểm soát external MCP/config discovery của Claude

Namespace mount ẩn home/project là evidence filesystem boundary, **không** tự chứng minh adapter không có discovery path riêng. Cần kiểm tra bằng source contract và fixture upstream riêng:

### 4.1 Xác định mọi nguồn cấu hình

Lập allowlist/denylist rõ cho:

- user settings;
- project/local settings;
- managed settings/policy;
- environment variables;
- command-line flags;
- hooks/plugins;
- built-in MCP servers;
- external/project MCP declarations;
- adapter-generated or inherited config.

Profile `forgerust_read_only` và `forgerust_staged_edit` chỉ được có:

```text
servers = [forgerust]
```

Không merge danh sách user/project/external. `direct_text_only` vẫn là profile riêng với `servers=[]`, không phải fallback cho ForgeRust profile.

### 4.2 Test declaration và actual startup

Test phải kiểm tra cả host declaration lẫn behavior thực tế:

- host tạo đúng một server `forgerust`;
- adapter sửa/thêm/bớt server bị từ chối trước prompt;
- user/project config chứa canary MCP không được khởi chạy;
- hook/plugin canary không được chạy;
- tool ngoài registry không xuất hiện trong `tools/list`;
- server `forgerust` dùng đúng bound endpoint/token/session;
- session/project override bị deny;
- MCP EOF/bridge failure không fallback sang MCP rỗng.

Canary phải vô hại, không có executable tùy ý và không ghi source/secret. Assertion chỉ ghi bounded event/status, không ghi raw config hoặc token.

Nếu upstream Claude không cho phép tắt/chặn một nguồn discovery bằng contract chính thức hoặc runner policy, profile live phải `BLOCKED`; không dùng environment marker hoặc mount layout làm bằng chứng đủ.

## 5. P0 — OS Ctrl-C end-to-end

Các test hiện tại đã chứng minh cancel bằng future/notification trong supervisor, nhưng chưa chứng minh Ctrl-C thật từ terminal. Thêm test subprocess/PTY riêng, không bỏ `#[ignore]` khỏi live test có phí:

```text
spawn forgerust agent run dưới PTY
  → chờ handshake và text delta
  → gửi SIGINT/Ctrl-C vào đúng process group/PTY
  → quan sát session/cancel nếu contract hỗ trợ
  → chờ bounded grace period
  → verify result cancelled hoặc cleanup fallback
  → verify broker/MCP/adapter/scratch cleanup
```

Phải phân biệt:

```text
ctrl_c_received
cancel_requested
adapter_cancel_acknowledged
leader_exited
descendants_reaped
broker_closed
mcp_closed
scratch_cleaned
```

Không gọi `kill()` hoặc drop future là bằng chứng Ctrl-C. Không coi text partial là completion. Nếu platform/PTY không chứng minh được signal route, ghi `NOT VERIFIED`.

## 6. P0 — Detached descendant accounting

Mở rộng runner fixture để child:

- sinh descendant;
- tách process group/session bằng `setsid`;
- giữ stdout/stderr pipe mở;
- cố chạy quá thời hạn;
- thử ghi scratch và path ngoài namespace;
- kết thúc ở success, error, timeout, cancel và caller-abort.

Runner phải ghi evidence riêng cho:

- leader process exit;
- descendant còn chạy hay không;
- descendant bị containment boundary thu hồi hay chỉ bị PID 1 reap;
- pipe đã đóng;
- broker/MCP route đã đóng;
- scratch đã cleanup.

Không dùng PID pattern sweep. Không claim `descendants_reaped` nếu chỉ gửi signal cho process-group leader. Nếu bubblewrap PID namespace chỉ chứng minh descendant không còn sống trong namespace sau deadline nhưng không chứng minh host-wide reap, report phải nói chính xác phạm vi đó.

`Drop` guard chỉ là best-effort signal/close khi caller abort; không gọi Drop là synchronous cleanup hoặc transaction rollback. Production await path phải có bounded `cleanup()` và test kiểm tra outcome.

## 7. P1 — Claude live smoke, chỉ khi đủ điều kiện

Chỉ chạy sau khi Claude version, contract, auth consent, runner và discovery policy đạt:

### Completion/read

- dùng prompt vô hại, không gửi source/diff/secret;
- `initialize` và `session/new` thành công;
- MCP readiness trước prompt nếu dùng ForgeRust profile;
- `tools/list` đúng catalog;
- model gọi `file_read` theo path/range từ fixture đã tạo qua FileService;
- ít nhất hai text delta khi turn còn mở;
- chỉ `end_turn` là completion success;
- không log raw transcript/content ngoài assertion bounded.

### Cancel

- chạy lượt riêng;
- đợi delta đầu tiên khi process còn sống;
- gửi Ctrl-C thật qua PTY hoặc contract cancel đã được chứng minh;
- ghi riêng acknowledgement và cleanup fallback;
- verify không commit overlay implicit.

Nếu version vẫn `2.1.314`, kết quả đúng là:

```text
Claude = unsupported_version / BLOCKED
```

Không chạy prompt để cố lấy bằng chứng trái guard.

## 8. Test matrix và file dự kiến

### Production

- `src/cli/commands/agent.rs`: adapter selection, PTY/Ctrl-C lifecycle và fail-closed mapping;
- `src/cli/commands/agent_runner.rs`: capability evidence, descendant ownership và cleanup outcome;
- `src/cli/commands/agent_broker.py`: route/config isolation và bounded relay policy;
- `src/cli/commands/agent_namespace.py`: namespace probes, process containment và cleanup;
- `src/modules/mcp/agent_session.rs`: exact declaration/catalog/readiness, session/token binding;
- `src/modules/files/agent_workspace.rs`: trusted profile/bootstrap, không mount auth store tùy ý.

### Tests

- `tests/agent_claude_contract.rs`: contract fixture riêng Claude, ignored nếu cần upstream binary/credential;
- `tests/agent_runner_live.rs`: bổ sung PTY Ctrl-C và detached descendant cases;
- `tests/agent_mcp.rs`: canary external/user/project MCP denial và session binding;
- `tests/agent_acp.rs`: version/profile fail-closed và no-spawn assertions.

Mỗi test phải ghi backend/profile/boundary và phân biệt local fixture, live opt-in, blocked, ignored. Không cộng số test giữa các target thành aggregate giả.

## 9. Validation và report

Chạy local theo thứ tự, không có Cargo process cạnh tranh:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test file_read -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Live Claude/Ctrl-C tests phải opt-in rõ ràng và không chạy trong CI nếu thiếu consent/credential. Report tách:

- Codex local/live evidence đã có;
- Claude contract/live;
- external discovery;
- OS filesystem/network;
- Ctrl-C;
- descendant cleanup;
- local regression;
- Remote CI exact SHA `07cb042` đã PASS;
- gate còn blocked/not verified.

Nếu source mới được sửa sau `07cb042`, Remote CI cũ không xác nhận source mới; cần exact SHA/run mới. Nếu chỉ sửa docs, ghi docs-only và không nâng source evidence.

## 10. Definition of Done Revision 11

Revision 11 chỉ có thể đóng các gap của Phase 1 khi:

1. Claude version/contract được xác minh riêng hoặc bị chặn đúng trước spawn.
2. Claude không tự merge user/project/external MCP, hooks hoặc plugins ngoài policy trong phạm vi đã chứng minh.
3. Codex evidence cũ vẫn được giữ riêng, không bị ghi đè bởi Claude result.
4. Ctrl-C end-to-end có evidence hoặc được ghi `NOT VERIFIED` theo platform.
5. Detached descendant accounting phân biệt containment, kill, reap và pipe cleanup.
6. Không có host network, arbitrary credential mount, prompt-supplied endpoint hoặc bypass marker.
7. `edit_commit` vẫn host-approval-gated; ACP permission không phải approval.
8. Local validation và Remote CI được gắn exact source SHA; không dùng run cũ cho source mới.
9. Phase 1 chỉ chuyển khỏi `PARTIAL` khi các gate bắt buộc thực sự đạt; nếu Claude/discovery/Ctrl-C còn thiếu thì giữ `PARTIAL`.

Kết quả đúng khi chưa đủ điều kiện là `unsupported_version`, `BLOCKED` hoặc `NOT VERIFIED`, không phải thêm bypass để làm checklist xanh.
