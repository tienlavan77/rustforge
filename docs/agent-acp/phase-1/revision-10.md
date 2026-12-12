# Agent ACP — Phase 1, Revision 10: Đóng gate live, OS isolation và Remote CI

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 8 và hướng dẫn Revision 9. Trạng thái hiện tại: **PARTIAL**. Revision 8 đã có staged-edit local và host approval; Revision 9 đã chốt hướng `file_read` theo path/range. Revision 10 tập trung vào ba gate còn thiếu của **chính Phase 1**: live Codex/Claude, OS runner isolation và Remote CI. Không đẩy các gate này sang Phase 2; không dùng fixture local để thay thế bằng chứng live hoặc remote.

## 1. Kết luận phạm vi Phase 1

Ba gate sau phải được hoàn tất hoặc phân loại rõ trước khi đóng Phase 1:

```text
Phase 1
  ├── ACP transport/lifecycle
  ├── Codex direct live
  ├── Claude direct live
  ├── OS runner isolation
  └── Remote CI trên exact source SHA
```

| Gate | Vai trò | Trạng thái từ report |
| --- | --- | --- |
| Live Codex/Claude | Chứng minh adapter upstream thật thực hiện ACP handshake, stream, completion, cancel và cleanup | `BLOCKED` / `NOT VERIFIED` |
| OS runner isolation | Chứng minh adapter không có quyền tùy ý ngoài profile được cấp | `NOT VERIFIED` |
| Remote CI | Chứng minh source SHA cuối chạy được trong môi trường CI được chỉ định | `NOT RUN` |

Các phần ACP → ForgeRust MCP, FileService, `file_read`, EditWorkspace và host approval đã được xây dựng ở các revision trước nhưng **không thay thế** ba gate này. Local fake adapter chỉ chứng minh production-bound plumbing; không chứng minh Codex/Claude compatibility, network policy hay OS sandbox.

Nếu thiếu bất kỳ gate bắt buộc nào, report phải giữ:

```text
Phase 1 = PARTIAL
```

Nếu adapter hoặc runner chưa đủ điều kiện để chạy, ghi `BLOCKED` hoặc `NOT VERIFIED`; không mở fallback chạy trên project thật.

## 2. P0 — Chốt profile và acceptance contract trước khi chạy live

Không chạy live bằng cách thêm một environment marker hoặc đổi `cwd`. Trước khi spawn, host phải dựng profile bất biến theo backend:

```text
direct_text_only
  servers = []
  tools = []
  no project binding

forgerust_read_only
  servers = [forgerust]
  tools = [file_read, code_read, code_search, code_grep]

forgerust_staged_edit
  servers = [forgerust]
  tools = readers + staged edit tools
  commit = host approval only
```

Live Codex/Claude trong Revision 10 chỉ được mở khi:

- executable là absolute path do operator cấu hình, không lấy từ prompt;
- backend/version đã được kiểm tra bounded và tương thích với adapter reference;
- auth profile được operator duyệt, credential store được mount/cấp riêng theo profile;
- runner implementation thực sự tồn tại và trả về capability evidence;
- network egress chỉ tới endpoint direct đã được duyệt;
- user/project/local config, hooks, plugins, external MCP và tool discovery ngoài declaration bị chặn hoặc có contract cưỡng chế tương ứng;
- scratch chỉ là workspace dữ liệu tối thiểu, không được mô tả là sandbox;
- consent ghi rõ backend, adapter/version, prompt mẫu không nhạy cảm, dữ liệu gửi, chi phí có thể phát sinh và cleanup.

Nếu một điều kiện chưa đạt, trả lỗi trước prompt, ví dụ:

```text
profile_unavailable
unsupported_version
missing_auth_profile
runner_unavailable
```

Không nhận endpoint, command, key, root, project ID, workspace ID hoặc cờ bypass từ prompt/agent arguments.

## 3. P0 — Implement `AgentRunner`/supervisor có boundary OS thật

`src/cli/commands/agent.rs` hiện có process supervision và process-group cleanup fixture, nhưng process group không phải OS sandbox. Cần tách abstraction runner khỏi ACP transport:

```text
AgentRunner
  ├── validate profile
  ├── create isolated workspace
  ├── prepare allowlisted environment
  ├── apply filesystem/network/credential policy
  ├── spawn owned process group
  ├── expose bounded stdin/stdout/stderr
  ├── cancel/timeout/kill/reap
  └── return redacted lifecycle evidence
```

Runner phải fail closed nếu nền tảng không cung cấp cơ chế isolation đã chọn. Không dùng `Command` host thường, `env_clear()`, temp cwd, env marker hoặc test sentinel làm bằng chứng thay thế.

### 3.1 Filesystem boundary

Profile live cần chứng minh tối thiểu:

- adapter đọc được scratch được cấp, không đọc repo/project root, home thật hoặc secret store ngoài mount;
- adapter ghi được scratch được cấp, không ghi project, `.git`, home, global config hoặc path ngoài allowlist;
- symlink, bind mount và path escape không mở đường ra ngoài profile;
- scratch có quyền tối thiểu và cleanup sau success/error/timeout/cancel/EOF;
- FileService vẫn bảo vệ mọi ForgeRust MCP operation; runner isolation bảo vệ process adapter, hai boundary không được đánh đồng.

Nếu dùng container, VM hoặc OS sandbox, kiểm tra bằng probe vô hại do runner quản lý. Probe phải ghi evidence bounded như `denied`, `allowed_in_scratch`, `cleanup_completed`, không ghi marker path tuyệt đối hoặc stderr thô vào report.

### 3.2 Network và credentials

- Chỉ allow egress tới endpoint direct đã duyệt cho backend tương ứng.
- Chặn proxy, redirect, endpoint override và gateway ngoài policy.
- Không truyền provider key qua argv, prompt, MCP child, log hoặc repo.
- Credential phải đến từ profile/secret mount được kiểm soát; không copy toàn bộ home/login store.
- Test sentinel không được xuất hiện trong argv, env không cần thiết, stdout, stderr, transcript hoặc artifact.
- Không coi việc không thấy secret trong log là bằng chứng secret không thể bị process đọc; cần runner/credential mount evidence.

### 3.3 Process descendants và cancel

Runner phải sở hữu process tree trong giới hạn nền tảng đã chứng minh:

- spawn adapter trong process group/session riêng;
- kiểm tra child trực tiếp và descendant do fixture tạo;
- test child cố tách process group/session;
- dùng cgroup/subreaper/container/VM hoặc cơ chế chính thức tương đương nếu cần thu hồi descendant;
- phân biệt signal gửi thành công, adapter acknowledgement, process exit và cleanup hoàn tất;
- bounded grace period sau `session/cancel`, sau đó force cleanup thuộc run;
- không quét và kill PID theo pattern ngoài ownership.

`Drop` guard chỉ signal owned group và không tự được gọi là synchronous reap, subreaper hoặc OS sandbox. Nếu không chứng minh được detached descendant cleanup trên nền tảng chạy, ghi `NOT VERIFIED` và giữ live profile blocked.

## 4. P0 — Contract test riêng cho Codex và Claude

Không dùng một literal fake adapter chạy qua hai builder rồi gọi đó là hai contract tests. Mỗi backend cần evidence riêng:

### 4.1 Codex

- Xác minh binary Codex ACP thực tế và Codex CLI version tương thích.
- Xác minh wire declaration, `session/new`, MCP declaration, config discovery và permission behavior đúng revision adapter.
- Kiểm tra host chỉ cung cấp đúng ForgeRust MCP server khi dùng profile ForgeRust; không merge user/project/external MCP.
- Chạy prompt mẫu không nhạy cảm trong runner cô lập.
- Quan sát ít nhất hai text delta trước completion và xác nhận `end_turn`.
- Chạy ca cancel khi đang stream; ghi cancel request, adapter event nếu có, process cleanup và exit code.
- Nếu auth/version/runner không đạt, ghi `BLOCKED`/`unsupported_version`, không retry bằng profile yếu hơn.

### 4.2 Claude

- Xác minh Claude ACP package và Claude Code version tối thiểu trước spawn.
- Chốt `settingSources`, MCP discovery, managed policy và permission behavior theo đúng source version; không suy từ Codex.
- Đảm bảo user/project/local settings không tự thêm server, hook, plugin hoặc tool ngoài profile.
- Chạy cùng hai ca completion/cancel trong runner cô lập, nhưng ghi kết quả riêng với Codex.
- Claude Code thấp hơn minimum adapter reference phải bị từ chối trước prompt; không upgrade global binary hoặc bỏ version guard để lấy PASS.

### 4.3 Evidence format

Mỗi backend ghi bảng bounded:

```text
backend
adapter/version evidence
runner/profile identifier
auth status (redacted)
ACP initialize
session/new
MCP readiness (nếu profile ForgeRust)
text deltas while turn open
completion stop reason
cancel requested / acknowledgement evidence
exit status
cleanup completed
artifact cleanup
```

Không ghi raw prompt, raw transcript, token, absolute secret path, provider key hoặc stderr chưa lọc. Probe `--version` không phải live prompt evidence; fake ACP không phải upstream compatibility evidence.

## 5. P1 — Live smoke matrix và negative tests

### 5.1 Positive cases

Cho từng backend và profile đã được duyệt:

1. Spawn thành công trong runner.
2. ACP initialize đúng protocol/version.
3. Session tạo đúng cwd/profile declaration.
4. Nếu dùng ForgeRust profile, MCP client authenticate đúng bound session và lấy catalog expected.
5. Nhận text delta khi process vẫn còn hoạt động.
6. Completion chỉ thành công với stop reason hợp lệ (`end_turn`).
7. MCP/adapter/runner cleanup hoàn tất và scratch bị dọn.

### 5.2 Negative cases

Không gửi source hoặc secret. Dùng fixture/probe vô hại để kiểm tra:

- marker ngoài scratch không đọc được;
- ghi ngoài scratch bị deny;
- user/project MCP config không được merge;
- adapter thêm server/tool hoặc sửa declaration bị host từ chối;
- missing auth/version/runner bị từ chối trước prompt;
- malformed/oversized ACP frame;
- wrong session/request ID;
- EOF trước completion;
- adapter không phản hồi cancel;
- timeout, protocol error, MCP EOF và bridge failure;
- child/descendant cleanup sau success/error/cancel;
- credential sentinel không xuất hiện trong output/artifact.

Mỗi negative test phải ghi đúng boundary đã chứng minh. Không suy từ một marker test sang toàn bộ OS sandbox.

## 6. P1 — Remote CI trên exact source SHA

Remote CI là validation gate của Phase 1, không phải feature để chuyển sang phase sau. Quy trình bắt buộc:

1. Hoàn tất source change và local validation.
2. Kiểm tra working tree/diff; không đưa secret, raw transcript hoặc `.forgerust/tmp` artifact vào commit.
3. Commit/push source theo quy trình repository khi operator cho phép.
4. Ghi exact commit SHA, branch/ref, workflow name, run ID/URL và thời điểm chạy.
5. Xác nhận CI checkout đúng SHA, không dùng baseline cũ hoặc branch khác.
6. Chạy các job liên quan ACP/MCP, test serial và validation script theo workflow.
7. Phân loại `passed`, `failed`, `cancelled`, `skipped`, `ignored`; không coi skipped/ignored là PASS.
8. Nếu CI dùng credential/schema disposable, ghi ownership và cleanup; không log DB URL/key.
9. Chỉ ghi Remote CI PASS khi toàn bộ required jobs của exact SHA đạt; nếu không, giữ `NOT RUN`, `BLOCKED` hoặc `FAILED` đúng thực tế.

Local `cargo test --all-targets` không thay thế Remote CI. Remote CI của Revision cũ cũng không xác nhận source Revision 10. Không claim remote evidence trước khi source được push và run hoàn tất.

## 7. P1 — Report và Definition of Done

Append vào `docs/agent-acp/phase-1/report.md` theo các mục tách biệt:

```text
Revision 10
- runner/profile implementation
- Codex contract/live
- Claude contract/live
- filesystem isolation
- network/credential isolation
- cancel/process descendants/cleanup
- local regression
- remote CI exact SHA
- blocked/unsupported/not verified
```

Definition of Done của Revision 10:

1. Live profile không spawn nếu thiếu runner isolation, auth hoặc version evidence.
2. Codex và Claude có contract evidence riêng, không dùng fixture chung để thay thế.
3. Completion/stream/cancel/cleanup được chứng minh riêng theo backend hoặc được ghi blocked.
4. Adapter không đọc/ghi ngoài filesystem profile trong phạm vi OS boundary đã công bố.
5. Network và credential policy không vượt profile.
6. Descendant cleanup và cancel được phân biệt theo evidence thực tế.
7. Remote CI chạy trên exact source SHA và kết quả được ghi đầy đủ.
8. Không log secret/raw prompt/raw transcript/raw stderr.
9. Local PASS, live PASS, blocked và remote CI được tách riêng.
10. Nếu thiếu một gate, Phase 1 vẫn `PARTIAL`, không chuyển claim sang Phase 2.

## 8. Thứ tự triển khai đề xuất

```text
1. Read report/revision hiện tại và giữ nguyên các acceptance limits.
2. Tạo AgentRunner interface và profile validation fail-closed.
3. Chọn một cơ chế OS isolation có tài liệu/evidence rõ ràng.
4. Viết fixture negative cho filesystem/network/credential/descendant.
5. Viết contract test riêng Codex và Claude.
6. Chạy local targeted + full serial validation.
7. Operator duyệt live consent, auth profile và chi phí.
8. Chạy Codex live trong runner.
9. Chạy Claude live trong runner; nếu version không đạt thì giữ blocked.
10. Push exact source SHA và chạy Remote CI.
11. Append report với evidence đã lọc và trạng thái Phase 1.
```

Không tự cài adapter, tự đăng nhập, tự nâng binary, mở endpoint tùy ý hoặc commit/push nếu chưa có authorization tương ứng. Khi không có runner hoặc auth profile thật, kết quả đúng là fail-closed và `PARTIAL`, không phải dựng thêm bypass để làm xanh checklist.

## 9. Cập nhật từ operational preflight 2026-12-12

Report sau Revision 9 đã có thêm bằng chứng quan trọng nhưng **chưa đóng gate live**:

- Codex CLI global `0.175.0`, Codex ACP local `2.13.0`, package dependency Codex `0.172.0`; phải ghi riêng ba version này, không coi chúng là cùng một artifact.
- Upstream `codex-acp` thật đã chạy trong bubblewrap và hoàn tất `initialize` ACP protocol 1. Đây là upstream handshake evidence, không phải completion, streaming, MCP tool-read hoặc cancel evidence.
- Probe bubblewrap đạt 6/6 case: home/project/host etc bị ẩn, scratch ghi được, system read-only và network bị deny. Đây là evidence của probe configuration, chưa phải `AgentRunner` production hoặc gateway-only egress.
- Probe đã kill/reap bounded sau initialize, nhưng chưa chứng minh adapter cancel acknowledgement, streaming, detached-descendant cleanup hoặc prompt completion.
- Gateway/API discovery authenticated GET models trả HTTP 200. Đây chỉ là gateway discovery/auth evidence; không được nâng thành model completion hoặc ACP live success.
- Hai lần probe đầu fail do mount runtime/package resolution; sau khi sửa mount allowlist và `CODEX_PATH`, handshake pass. Phải ghi các lần fail trung gian riêng, không tính là PASS.
- `from_environment` trong `src/cli/commands/agent.rs` vẫn tạo `DirectProfile { available: false }` ngay cả khi marker isolation/auth là verified. Đây là blocker implementation runner, không phải lỗi tài khoản.
- Network namespace hiện deny cả gateway và endpoint MCP host. Không mở network host để lấy live PASS; cần broker/runner transport giới hạn gateway và bound MCP.

## 10. Hướng dẫn code tiếp theo — broker/runner thay vì bypass guard

### 10.1 Tách capability evidence khỏi environment marker

Sửa `src/cli/commands/agent.rs` theo hướng `AgentRunner`/`RunnerCapabilities` được tạo từ host implementation thật:

```text
from_environment
  → validate executable/version/auth reference
  → acquire trusted AgentRunner
  → runner.capabilities()
  → verify filesystem/network/credential/process guarantees
  → construct DirectProfile { available: true, evidence }
```

`FORGERUST_AGENT_ISOLATION=verified` và `FORGERUST_AGENT_AUTH_REF=verified` chỉ là input kiểm tra/operator metadata; chúng không được tự biến profile thành available. Nếu không có runner object được host cấp và capability evidence đủ, vẫn trả `profile_unavailable` trước spawn.

Capability evidence phải có scope và expiry, tối thiểu:

```text
backend
adapter version
filesystem policy
network allowlist identity
credential mount identity (redacted)
process ownership/reap mode
created-at / expires-at
```

Không serialize token, absolute secret path, raw mount path hoặc credential vào profile, ACP declaration, argv hay log.

### 10.2 Thiết kế gateway-only egress

Bubblewrap probe hiện deny toàn network, nên không thể dùng nó trực tiếp cho prompt live cần gateway/MCP. Implement một broker/runner boundary rõ ràng:

```text
adapter sandbox
  ├── no direct internet
  ├── no host network
  └── egress only through trusted broker
        ├── approved gateway endpoint
        └── approved ForgeRust MCP bridge endpoint
```

Broker phải:

- nhận route/profile từ trusted host state, không từ prompt;
- allowlist exact gateway origin và bound MCP endpoint/session;
- reject proxy, redirect, endpoint override, arbitrary DNS/connect target và cross-project MCP;
- không expose provider credential cho adapter nếu broker có thể giữ credential host-side;
- giới hạn request/response size, timeout, connection count và lifecycle theo ACP run;
- đóng route khi adapter success/error/EOF/timeout/cancel hoặc MCP session đóng;
- trả lỗi redacted, không log header/token/body raw.

Nếu adapter bắt buộc tự giữ credential hoặc mở kết nối trực tiếp mà runner không giới hạn được, profile phải `BLOCKED`; không đổi namespace thành host network.

### 10.3 Nối runner với ACP supervisor

Không thêm một đường spawn riêng cho live. Tái sử dụng transport ACP hiện có:

```text
validate profile
  → runner.prepare()
  → runner.spawn(adapter)
  → initialize/session/new
  → MCP readiness nếu profile ForgeRust
  → prompt
  → cancel/timeout handling
  → runner.cleanup()
  → MCP cleanup
```

`runner.spawn()` phải trả handle sở hữu process và route/broker. ACP supervisor chỉ nhận bounded stdin/stdout/stderr từ handle; không tự mở path, network hoặc environment ngoài runner contract. Cleanup evidence phải tách:

```text
cancel_requested
adapter_cancel_acknowledged (chỉ khi có event evidence)
leader_exited
descendants_reaped
broker_closed
mcp_closed
scratch_cleaned
```

Thiếu một field không được suy thành PASS. `descendants_reaped` phải là evidence thật của cơ chế runner, không phải chỉ `kill` process group leader.

### 10.4 Codex live gate tiếp theo

Sau khi broker/runner production được nối và local negative tests pass, chạy theo thứ tự:

1. upstream Codex ACP `initialize` trong runner;
2. `session/new` với profile direct hoặc đúng một ForgeRust declaration;
3. MCP readiness và `tools/list` nếu dùng `forgerust_read_only`;
4. completion prompt vô hại, quan sát delta khi process còn sống và `end_turn`;
5. `file_read` path/range qua MCP nếu profile được duyệt;
6. cancel giữa stream;
7. verify broker, MCP, adapter, descendants và scratch cleanup.

Mỗi bước phải có timeout/budget bounded và không gửi source, diff, token hoặc raw transcript vào report.

### 10.5 Claude gate vẫn độc lập

Không suy Claude từ Codex bubblewrap probe. Trước khi chạy Claude phải có:

- Claude ACP package/source revision và Claude Code version đạt minimum;
- evidence riêng cho `settingSources`, MCP discovery, hooks/plugins và permission behavior;
- runner/broker profile riêng hoặc contract chứng minh profile dùng chung thực sự áp dụng được;
- completion/cancel/cleanup test riêng.

Nếu version Claude local không đạt minimum adapter reference, giữ `unsupported_version`/`BLOCKED` trước spawn.

## 11. Remote CI sau khi source runner hoàn tất

Các GitHub runs đã thấy thuộc SHA cũ `271f1598...`; một job failed và một job succeeded không phải evidence cho HEAD ACP hiện tại `6bc09ea...` hoặc source chưa commit. Sau khi implementation runner/broker hoàn tất:

1. chạy local validation tuần tự;
2. review diff và loại `.forgerust/tmp`, credential, transcript, generated runtime artifacts;
3. commit/push exact source SHA chỉ khi operator cho phép;
4. dispatch hoặc chờ workflow trên đúng SHA;
5. kiểm tra workflow checkout SHA, required jobs, test summary và cleanup;
6. append run ID/URL, SHA và trạng thái từng job vào report, không ghi secret.

Remote CI chỉ được đánh dấu PASS khi required jobs của exact source SHA pass. Runs của `271f159...` và local bubblewrap probe chỉ được ghi là historical/preflight evidence.

## 12. Trạng thái sau preflight

```text
Codex ACP initialize trong bubblewrap       PASS (preflight only)
OS probe 6/6                                PASS (probe configuration only)
Gateway model discovery                    PASS (HTTP 200 discovery only)
Codex completion/stream/file_read/cancel   NOT VERIFIED
Gateway-only production egress             NOT VERIFIED / BLOCKED
AgentRunner production integration         BLOCKED (available=false)
Claude contract/live                       NOT VERIFIED / BLOCKED
Remote CI exact current SHA                NOT RUN
Phase 1                                    PARTIAL
```

Không được cập nhật report thành Phase 1 complete chỉ vì upstream initialize và OS probe đã pass. Revision 10 chỉ hoàn tất khi runner production, gateway/MCP egress, Codex và Claude evidence riêng, process cleanup và Remote CI exact SHA đã được chứng minh; nếu thiếu, giữ `PARTIAL` chính xác.
