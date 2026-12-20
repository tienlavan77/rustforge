# Agent ACP — Phase 1, Revision 13: Chuẩn bị `claude-agent-acp` upstream riêng trên máy

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 12. Trạng thái hiện tại: **PARTIAL**. Phần còn thiếu cụ thể là một executable/package `claude-agent-acp` upstream riêng được cài và pin trên máy operator để có thể kiểm chứng contract Claude độc lập với Codex.

## 1. Kết luận về phase

Phần này làm trong **Phase 1**, không chuyển sang Phase 2.

Lý do:

- `claude-agent-acp` là adapter runtime bắt buộc để đóng các gate Phase 1: initialize, `session/new`, MCP declaration, `tools/list`, prompt streaming, cancel và cleanup.
- Claude Code CLI `2.1.346` hiện đã vượt minimum reference `2.1.328`, nhưng ForgeRust vẫn chưa có executable `claude-agent-acp` upstream riêng trên máy.
- Khi chưa có adapter thật, các kết quả hiện tại chỉ chứng minh version guard/discovery policy fail-closed; chưa chứng minh Claude ACP contract, ForgeRust MCP binding hoặc live model turn.
- Không được đánh dấu Phase 1 PASS chỉ vì đã nâng Claude Code CLI hoặc vì Codex runner/live đã PASS.

Phân loại hiện tại:

```text
Claude upstream adapter: BLOCKED — prerequisite chưa có trên máy
Claude live/contract/MCP discovery: NOT RUN
Phase 1: PARTIAL
```

## 2. Mục tiêu triển khai trên máy

Cài hoặc build một bản upstream `claude-agent-acp` riêng, không sửa binary Claude Code global để giả lập adapter. Bản adapter phải có:

1. source repository/package và revision rõ ràng;
2. executable path tuyệt đối, không nằm trong project workspace;
3. version output và checksum artifact ghi nhận được;
4. cách khởi động ACP stdio ổn định;
5. contract tương thích với ACP protocol 1 mà ForgeRust đang dùng;
6. khả năng nhận MCP declaration do ForgeRust truyền vào;
7. policy tắt user/project/local settings, external MCP, hooks và plugins khi chạy ForgeRust profile;
8. auth consent do operator cung cấp, không tự login và không copy credential store vào scratch;
9. runner profile có isolation, broker và cleanup evidence tương đương contract đã dùng cho Codex.

Adapter upstream không trở thành MCP server mới. Kiến trúc vẫn là:

```text
ForgeRust host
  ├── ACP client
  │     └── claude-agent-acp upstream executable
  └── ForgeRust MCP server: forgerust

claude-agent-acp = ACP adapter + MCP client
ForgeRust = MCP server duy nhất cho profile tích hợp
```

## 3. Không làm trong bước chuẩn bị

Không thực hiện các hành động sau chỉ để làm test xanh:

- không hạ minimum Claude Code từ `2.1.328`;
- không dùng `FORGERUST_CLAUDE_CODE_VERSION` hoặc marker môi trường làm bằng chứng version;
- không trỏ `FORGERUST_CLAUDE_ACP` vào `claude` CLI rồi gọi đó là `claude-agent-acp`;
- không dùng Codex ACP binary cho backend Claude;
- không truyền `mcpServers=[]` cho `forgerust_read_only` hoặc `forgerust_staged_edit`;
- không merge MCP/config từ `$HOME`, project `.claude`, local settings, managed policy, hooks hoặc plugins;
- không copy OAuth/token/login store thật vào namespace hoặc scratch;
- không tự đăng nhập, tự gửi prompt tính phí hoặc tự nâng binary global khi chưa có operator consent;
- không đưa endpoint, credential mount hoặc executable tùy ý vào prompt/CLI input;
- không commit secret, package cache chứa credential, raw transcript hoặc runtime artifact.

`direct_text_only` được phép không có MCP, nhưng đó không phải bằng chứng cho integrated ForgeRust profile.

## 4. Checklist cài đặt và pin artifact trên máy

### 4.1 Xác định artifact upstream

Ghi lại trước khi chạy:

```text
package/repository: claude-agent-acp
upstream source revision/tag:
package manager và lockfile revision:
adapter version:
Claude Code version:
Node/runtime version nếu có:
OS/architecture:
```

Ưu tiên package/repository upstream đã được đọc source và README. Nếu package chưa có release ổn định, dùng commit pin cụ thể; không dùng `latest` trong acceptance evidence.

### 4.2 Cài trong prefix riêng

Cài vào một prefix riêng do operator chọn, ví dụ:

```text
<private-prefix>/claude-agent-acp/<version>/bin/claude-agent-acp
```

Yêu cầu:

- không cài đè `/usr/bin/claude` hoặc binary Claude Code hiện có;
- không đặt executable trong thư mục source project;
- không resolve executable theo current working directory;
- `FORGERUST_CLAUDE_ACP` phải là absolute path tới artifact đã kiểm tra;
- prefix và parent directory không chứa symlink ngoài policy;
- quyền file và owner được ghi nhận; không dùng file world-writable.

Sau khi cài, ghi nhận bounded evidence:

```bash
realpath <absolute-adapter-path>
sha256sum <absolute-adapter-path>
<absolute-adapter-path> --version
```

Nếu adapter không hỗ trợ `--version`, phải dùng package metadata/source revision và một probe ACP bounded; không đoán version từ tên file.

### 4.3 Cấu hình ForgeRust

Chỉ cấu hình executable sau khi artifact đã được kiểm tra:

```bash
export FORGERUST_CLAUDE_ACP=/absolute/path/to/claude-agent-acp
```

Không đặt version bằng environment marker để bypass probe. `agent_contract.rs` vẫn phải probe executable thật và `agent.rs::adapter_executable` vẫn phải enforce absolute path.

## 5. Contract gate riêng cho Claude

Trước live prompt, bổ sung/kiểm chứng theo thứ tự:

1. **Executable gate**: path tồn tại, regular file, executable, checksum/revision đúng.
2. **Version gate**: Claude Code thật đạt `>=2.1.328`; adapter revision được pin riêng.
3. **ACP handshake**: `initialize` trả protocol 1 và capabilities phù hợp.
4. **Session gate**: `session/new` dùng scratch cwd bounded, không dùng project root ngoài profile binding.
5. **MCP declaration gate**: integrated ForgeRust profile nhận đúng một server `forgerust`.
6. **Discovery gate**: setting sources là allowlist rỗng hoặc cơ chế equivalent được upstream chứng minh; user/project/local MCP không được merge.
7. **Permission gate**: request phải tương quan session/tool-call; không tự approve filesystem, terminal, endpoint hoặc commit.
8. **Cancel gate**: `session/cancel` hoặc Ctrl-C mapping được chứng minh riêng; cleanup fallback vẫn bắt buộc.
9. **Cleanup gate**: leader, descendants, broker, MCP connection, pipes và scratch có evidence bounded.

Nếu bất kỳ gate nào chưa có bằng chứng, trả `profile_unavailable`, `unsupported_version`, `BLOCKED` hoặc `NOT VERIFIED`; không fallback sang direct text không MCP để giả lập integrated profile.

## 6. Discovery/MCP canary bắt buộc

Dùng canary vô hại và không chứa secret để kiểm tra adapter thật:

- user MCP canary: không được start;
- project/local MCP canary: không được start;
- user/project hook và plugin canary: không được execute;
- adapter không được tự thêm hoặc sửa server `forgerust`;
- `tools/list` chỉ trả registry snapshot được host cho phép;
- endpoint, token, session và project binding phải đến từ host/broker state;
- MCP bridge failure không được biến thành `servers=[]`;
- `edit_commit` không được xuất hiện như quyền tự động của adapter.

Log chỉ ghi event bounded:

```text
started | denied | not_seen | cleanup_completed
```

Không ghi raw config, adapter stderr, token, prompt hoặc transcript model.

Nếu upstream adapter vẫn luôn merge `settingSources=[user, project, local]` hoặc không cung cấp cơ chế tắt external discovery, Claude integrated profile tiếp tục **BLOCKED** dù executable đã cài thành công.

## 7. Live acceptance sau khi adapter có trên máy

Chỉ chạy khi version, auth consent, runner isolation và discovery policy đều PASS.

### 7.1 Completion + ForgeRust `file_read`

- `initialize` PASS;
- `session/new` PASS;
- MCP readiness PASS trước prompt;
- đúng một MCP server `forgerust`;
- `tools/list` đúng catalog profile;
- model gọi `file_read` bằng `path`, `start_line`, `end_line`, `max_bytes`;
- kết quả chứng minh đúng range/checksum/source, không đặt marker trong prompt;
- có ít nhất hai text deltas trước completion;
- chỉ `stopReason=end_turn` là success;
- không có implicit overlay commit;
- process, broker, MCP connection và scratch được cleanup.

### 7.2 Cancel riêng

- mở một session riêng;
- chờ delta đầu tiên;
- gửi Ctrl-C thật hoặc `session/cancel` đã chứng minh đúng session;
- ghi riêng `cancel_requested` và `adapter_cancel_acknowledged`;
- nếu adapter không ack, force cleanup bounded;
- xác nhận không còn child/descendant thuộc run và không có mutation/commit ngoài approval.

Không dùng Codex live evidence để thay thế bất kỳ bước nào ở trên.

## 8. Files/code cần cập nhật sau khi adapter sẵn sàng

Chỉ sửa source khi contract thực tế cho thấy cần thiết:

- `src/cli/commands/agent_contract.rs`: probe version, adapter revision và discovery policy fail-closed;
- `src/cli/commands/agent.rs`: Claude-specific lifecycle, MCP declaration, permission/cancel/status mapping;
- `src/cli/commands/agent_runner.rs`: capability evidence và cleanup outcome nếu Claude có khác biệt đã chứng minh;
- `src/cli/commands/agent_broker.py`: chỉ thêm route/credential mapping nếu upstream contract yêu cầu và đã được allowlist;
- `src/cli/commands/agent_namespace.py`: canary/discovery/descendant probes;
- `src/modules/mcp/agent_session.rs`: exact server declaration, catalog và session binding;
- `tests/agent_claude_contract.rs`: executable/version/no-spawn/discovery contract;
- `tests/agent_acp.rs`: Claude MCP, permission, cancel và no-fallback behavior;
- `tests/agent_mcp.rs`: catalog/readiness/session binding và canary denial.

Không sửa minimum version hoặc nới policy chỉ để adapter hiện tại chạy được.

## 9. Validation và evidence report

Sau khi có adapter, chạy tuần tự trên source cuối:

```text
cargo fmt --all
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_claude_contract -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_runner_live -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu source thay đổi sau SHA `07cb04276cd5d7a075012bbf2f44765addbefea8`, phải gắn Remote CI với exact source SHA mới. Remote CI cũ chỉ xác nhận source/config của SHA cũ; không dùng nó để claim Claude adapter mới.

Report phải tách rõ:

- artifact path, package version, upstream commit và checksum;
- Claude Code version và adapter version, không trộn hai loại;
- contract handshake/session/MCP/discovery;
- live completion/file_read và cancel;
- local passed/failed/ignored;
- Remote CI exact SHA;
- auth/credential scope và dữ liệu không được ghi log;
- các phần vẫn `BLOCKED`, `NOT VERIFIED` hoặc out-of-scope.

## 10. Definition of Done Revision 13

Revision 13 chỉ đóng phần Claude upstream khi:

1. `claude-agent-acp` upstream riêng tồn tại trên máy với path tuyệt đối, version/revision/checksum rõ ràng.
2. ForgeRust trỏ đúng executable qua `FORGERUST_CLAUDE_ACP`; không dùng Claude CLI hoặc Codex binary thay thế.
3. Claude Code version probe thật đạt minimum; marker giả bị từ chối.
4. ACP initialize/session và MCP declaration được kiểm chứng độc lập.
5. Chỉ ForgeRust MCP server xuất hiện trong integrated profile.
6. User/project/external MCP, hooks và plugins không được bypass discovery policy trong phạm vi evidence.
7. Completion, `file_read`, streaming, cancel và cleanup có live evidence riêng của Claude.
8. Không có host network tùy ý, credential mount tùy ý, endpoint từ prompt hoặc implicit commit.
9. Local và Remote CI evidence gắn đúng source SHA; ignored tests không được tính là PASS.
10. Nếu chưa đạt bất kỳ điều kiện nào, ghi đúng `BLOCKED`/`NOT VERIFIED` và giữ Phase 1 ở **PARTIAL**.

## 11. Trạng thái được phép ghi vào report

### Adapter chưa có trên máy

```text
Claude upstream adapter: BLOCKED — missing claude-agent-acp artifact
Claude contract/live: NOT RUN
Phase 1: PARTIAL
```

### Adapter có nhưng discovery chưa chứng minh

```text
Claude upstream adapter: PASS artifact/preflight
Claude contract: PARTIAL hoặc PASS theo gate đã chạy
Claude discovery/live: BLOCKED hoặc NOT VERIFIED
Phase 1: PARTIAL
```

### Chỉ sau full evidence

```text
Claude upstream adapter: PASS
Claude contract + MCP discovery + live completion/cancel: PASS trong phạm vi profile
Phase 1: chỉ xem xét chuyển trạng thái sau khi mọi gate khác cũng có exact evidence
```
