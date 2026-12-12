# Agent ACP — Phase 1, Revision 7: Nghiệm thu ACP → MCP read-only và mở rộng contract

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 6. Trạng thái đầu vào: **PARTIAL**. Revision 6 đã chạy được lifecycle ACP → MCP ForgeRust thật trong fixture offline: ACP adapter giả mở MCP client qua bridge, gọi `tools/list` và `file_read` qua FileService. Revision 7 không quay lại `mcpServers=[]`; tài liệu này hướng dẫn củng cố read-only production path và chuẩn bị contract adapter thật.

## 1. Kết luận từ Revision 6

Revision 6 đã vượt qua mức policy placeholder:

```text
ACP supervisor
  → BoundMcpSession của ForgeRust
  → bridge stdio do ForgeRust sở hữu
  → MCP endpoint loopback có token
  → MCP server/session
  → registry admission
  → FileService
  → read-only result
```

Bằng chứng local/offline hiện có:

- endpoint MCP thật theo từng session;
- project identity được kiểm tra server-side;
- token opaque, TTL, single authenticated connection và cross-session rejection;
- catalog giới hạn còn `file_read`, `code_read`, `code_search`, `code_grep`;
- `tools/call` đi qua admission và tool path hiện có;
- `file_read` đọc project đúng qua FileService;
- `project_id`, `workspace_id`, `transaction_id` trong arguments bị từ chối;
- `write_file`, `edit_commit` và tool ngoài allowlist bị từ chối;
- ACP/MCP readiness guard và cleanup fixture đã pass;
- validation source cuối: full aggregate `395 passed / 0 failed / 1 ignored`.

Các kết quả trên là evidence **offline/fake ACP adapter**, chưa phải Codex ACP hoặc Claude ACP live. Không dùng fixture này để claim external MCP discovery đã bị vô hiệu hóa trong adapter upstream.

## 2. Mục tiêu Revision 7

Revision 7 tập trung vào bốn mục tiêu:

1. Đóng đầy đủ nghiệm thu read-only ACP → MCP ForgeRust bằng test matrix rõ ràng.
2. Tách và kiểm chứng contract MCP riêng của Codex ACP và Claude ACP trước live run.
3. Củng cố các boundary bảo mật đã có: project binding, registry, FileService, endpoint lifecycle và logging.
4. Chuẩn bị staged-edit design nhưng chưa tự động mở quyền ghi hoặc `edit_commit`.

Definition of Done của Revision 7 không yêu cầu live Codex/Claude nếu thiếu runner isolation, auth, version hoặc adapter capability evidence. Khi thiếu gate, ghi **BLOCKED**, **NOT VERIFIED** hoặc **PARTIAL**, không thay bằng fake PASS.

## 3. P0 — Khóa read-only contract

### 3.1 Policy bất biến

Giữ policy tích hợp:

```text
servers = exactly [forgerust]
tools = exactly [file_read, code_read, code_search, code_grep]
project scope = trusted host/session context
file access = FileService
writes = denied
edit_commit = denied unless future host approval flow exists
external/user/project MCP = not accepted by ForgeRust policy
```

Không cho adapter hoặc agent cung cấp:

- `project_id`, root path, workspace ID hoặc transaction ID;
- executable, MCP command, endpoint hoặc arbitrary arguments;
- provider credential, API key hoặc auth header;
- server list bổ sung;
- approval state cho mutation.

Nếu request có scope override, trả lỗi redacted và không gọi tool handler. Không chỉ ẩn field khỏi `tools/list`; admission phải từ chối cả tool call trực tiếp.

### 3.2 Catalog phải là registry snapshot

`tools/list` phải tiếp tục lấy từ registry snapshot và visibility policy hiện có. Không tạo catalog riêng cho ACP. Khi registry hoặc policy thay đổi:

1. tạo snapshot tại thời điểm bound session;
2. lọc theo read-only allowlist;
3. dùng cùng snapshot cho `tools/list` và admission;
4. không cho agent session mutate registry;
5. giữ thứ tự deterministic và giới hạn response.

Test phải chứng minh tool bị ẩn cũng bị từ chối nếu gọi trực tiếp.

## 4. P0 — Củng cố BoundMcpSession và lifecycle

Giữ `BoundMcpSession` là owner của endpoint, credential, task và shutdown signal. Bổ sung hoặc xác minh các invariant sau:

- token không xuất hiện trong prompt, argv, stdout, stderr hoặc raw report;
- endpoint chỉ bind loopback và không dùng global shared socket;
- một session chỉ nhận connection hợp lệ theo policy single-connection;
- connection sai token không tiêu thụ session hợp lệ;
- session hết TTL không chấp nhận connection mới;
- close idempotent và bounded;
- Drop/future cancellation không để listener task sống lâu hơn owner;
- ACP setup failure trước khi spawn cũng thu hồi endpoint;
- adapter EOF, MCP EOF, timeout, protocol error, cancel và normal completion đều chạy cùng cleanup path;
- không fallback sang MCP rỗng trong profile `forgerust_mcp`.

Kiểm tra riêng thứ tự cleanup:

```text
stop prompt/adapter
  → close bridge
  → close MCP endpoint/task
  → reap owned child
  → remove session resources
```

Không claim cleanup descendant tự tách process group, subreaper hoặc cgroup nếu chưa có test OS-level tương ứng.

## 5. P0 — Củng cố server admission và FileService boundary

Trong `src/modules/mcp/server.rs`:

- chỉ resolve project từ `Session` đã được host bind;
- không đọc project scope từ tool arguments;
- tiếp tục kiểm tra project metadata và root identity trước khi mở session;
- giữ mọi file operation trên FileService;
- không dùng direct filesystem read trong acceptance để bypass boundary;
- lọc lỗi để không lộ root path, token, connection detail hoặc credential;
- giới hạn request frame, argument size, response size và thời gian xử lý.

Test read-only cần có ít nhất hai project:

- session A đọc được file của A;
- session A không đọc được file của B bằng path hoặc argument giả;
- `project_id` giả bị reject;
- path traversal/symlink policy vẫn do FileService quyết định;
- file không tồn tại trả lỗi domain đã lọc, không trả stack trace/raw path ngoài policy.

Không dùng test pass của `file_read` để claim adapter process đã được OS sandbox. FileService chỉ bảo vệ thao tác đi qua ForgeRust MCP.

## 6. P0 — Contract test riêng cho Codex và Claude

Không dùng một fixture literal lặp lại cho hai backend như bằng chứng độc lập. Tạo test/fixture riêng theo wire contract đã xác minh.

### Codex ACP

Kiểm tra theo revision source đã ghi trong report:

- vị trí declaration MCP trong `session/new`;
- tên server đúng `forgerust`;
- stdio fields đúng contract thực tế;
- server process được khởi động bởi adapter;
- bridge nhận đúng env/session binding;
- `tools/list` và `tools/call` trả kết quả/error đúng;
- adapter không merge server ngoài policy trong profile được chọn;
- shutdown/cancel đóng MCP child hoặc ForgeRust supervisor thu hồi được child.

Nếu Codex còn đọc/merge user/project MCP config mà không có official isolation switch, không mở live profile. Trả `profile_unavailable[forgerust_mcp]` trước prompt.

### Claude ACP

Kiểm tra riêng:

- vị trí declaration MCP và mapping từ ACP session config;
- interaction với `settingSources` user/project/local;
- `_meta` hoặc managed policy không làm phát sinh server ngoài allowlist;
- stdio startup, tool listing, call/result/error và shutdown;
- version gate của Claude Code/Claude ACP;
- credential/config directory có được cô lập hay không.

Claude Code dưới minimum reference đã ghi (`2.1.328`) phải tiếp tục trả `unsupported_version` hoặc `BLOCKED`, không tự upgrade global binary và không bỏ guard.

Giống nhau ở schema stdio không đủ chứng minh hai adapter có cùng behavior về discovery hoặc permission.

## 7. P1 — Test matrix Revision 7

### 7.1 Unit và policy

- chỉ server `forgerust` được chấp nhận;
- server name, command, endpoint hoặc tool ngoài policy bị reject;
- read-only allowlist không chứa mutation, shell, terminal hoặc arbitrary filesystem;
- scope override bị reject trước handler;
- malformed/oversized token, frame, argument và response bị reject;
- expired/used/cross-session handle bị reject;
- lỗi không chứa secret/path nhạy cảm.

### 7.2 Fake ACP + real ForgeRust MCP

- fake adapter gửi `session/new` với đúng declaration;
- host không gửi prompt trước MCP readiness;
- `tools/list` chỉ có bốn reader;
- `file_read` trả nội dung qua FileService;
- `code_read`, `code_search`, `code_grep` giữ project/session scope;
- direct call tới write tool và `edit_commit` bị deny;
- external declaration hoặc thêm server bị reject;
- session A không dùng token/handle của B;
- success, error, EOF, timeout, cancel và spawn failure đều cleanup endpoint/bridge.

### 7.3 Negative lifecycle tests

Bổ sung kiểm tra:

- client connect nhưng không authenticate;
- authenticate sai rồi client hợp lệ kết nối;
- client gửi frame không newline hoặc frame quá giới hạn;
- adapter trả `sessionId` nhưng không mở MCP;
- MCP `tools/list` sai catalog;
- MCP trả tool result sai session;
- task bị drop giữa lúc readiness;
- close gọi hai lần;
- bridge exit trước MCP cleanup.

Kết quả phải phân biệt `protocol_error`, `timeout`, `cancelled`, `mcp_unavailable` và `cleanup_completed`; không gom thành success.

## 8. P1 — Chuẩn bị staged edit nhưng chưa mở mặc định

Revision 7 chỉ thiết kế seam, chưa mở write tools trong ACP production profile.

Nếu triển khai bước chuẩn bị:

1. giữ `EditWorkspace` thuộc trusted MCP `Session`;
2. `edit_begin` tạo workspace thuộc session hiện tại;
3. `edit_file`, `write_file`, `delete_file`, `apply_patch` chỉ stage overlay;
4. `edit_status` và `edit_diff` đọc overlay;
5. file thật không đổi trước commit;
6. `edit_commit` không nằm trong default allowlist;
7. approval phải đến từ host UI/host session, không đến từ prompt hoặc tool argument;
8. commit dùng FileService, durable journal và transaction hiện có;
9. cross-session workspace/transaction bị reject;
10. cleanup policy phải nói rõ giữ hay discard overlay sau ACP completion/error/cancel.

Chỉ chuyển staged tools từ `NOT IMPLEMENTED` sang PASS sau khi có test overlay và approval end-to-end. Không gọi việc từ chối `edit_commit` là đã nghiệm thu commit flow.

## 9. P1 — Logging, observability và giới hạn claim

Cho phép log metadata không nhạy cảm:

- backend/profile name;
- lifecycle milestone;
- server name `forgerust`;
- bounded result status;
- cleanup completed;
- exit code đã lọc.

Không log:

- raw prompt hoặc raw MCP JSON;
- token, key, auth header hoặc endpoint credential;
- source/diff/file bytes nhạy cảm;
- raw stderr hoặc stack trace chứa path/secret;
- toàn bộ tool arguments nếu có thể chứa dữ liệu project.

Report phải tách:

```text
local unit/fake
real ForgeRust MCP fixture
Codex contract/live
Claude contract/live
FileService/project isolation
cleanup/orphan
OS runner isolation
remote CI
```

`PASS` của fixture chỉ chứng minh fixture. Không dùng local test để claim live adapter, OS sandbox hoặc remote CI.

## 10. Live gate và điều kiện mở profile

Chỉ cân nhắc live sau khi từng adapter có:

- executable/version đã xác minh;
- auth profile được operator duyệt;
- prompt mẫu không nhạy cảm và consent chi phí;
- runner isolation hoặc capability chính thức đã được chứng minh;
- external/user/project MCP discovery bị disable hoặc bị cô lập có evidence;
- MCP server identity `forgerust` và read-only catalog được quan sát;
- một `file_read`/code read thành công;
- cancel/timeout/EOF cleanup có evidence;
- không còn process/socket/artifact thuộc run.

Thiếu một gate thì giữ trạng thái tương ứng:

- `BLOCKED`: điều kiện vận hành chưa cho phép chạy;
- `NOT VERIFIED`: chưa có evidence cho capability;
- `UNSUPPORTED`: version/contract không đáp ứng;
- `PARTIAL`: chỉ một phần lifecycle đã pass.

Không gửi source, diff, token hoặc secret vào live test.

## 11. Validation và report update

Sau source change chạy tuần tự:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi exit code, passed/failed/ignored và cleanup riêng cho từng gate. Không cộng targeted counts vào full aggregate. Nếu database fixture cần schema disposable, ghi rõ schema scope và cleanup; không drop schema theo prefix hoặc sửa config global.

Append vào `report.md`:

- exact source/checksum evidence;
- read-only ACP → MCP fixture result;
- Codex contract fixture riêng;
- Claude contract fixture riêng;
- FileService/project isolation;
- negative/admission tests;
- endpoint/bridge/child cleanup;
- staged-edit status;
- live blocked/unsupported reasons;
- remote CI exact SHA/run.

## 12. Definition of Done

Revision 7 đạt mục tiêu read-only khi:

1. ACP fixture mở được MCP ForgeRust thật và gọi ít nhất một read tool qua FileService.
2. `tools/list` và admission dùng cùng registry/read-only snapshot.
3. Server ngoài `forgerust`, scope override và mutation đều bị reject.
4. Project/session binding không thể bị agent override.
5. Endpoint, token, bridge và task cleanup được kiểm tra trên mọi nhánh lifecycle fixture.
6. Codex và Claude có contract tests riêng, hoặc được ghi rõ `NOT VERIFIED/BLOCKED`.
7. Không claim staged edit/commit nếu chưa có overlay và host approval evidence.
8. Không claim OS sandbox, live adapter hoặc remote CI từ fixture local.

Theo report hiện tại, phần read-only fixture của Revision 6 đã đạt nền tảng cần thiết; phần còn thiếu chủ yếu là contract fixture độc lập cho từng adapter, external-discovery isolation, live gate và staged-edit design. Phase 1 tiếp tục **PARTIAL** cho tới khi các gate live/isolation được chứng minh.
