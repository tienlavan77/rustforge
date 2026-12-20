# Agent ACP Phase 1 Report

## Revision 1 — Direct ACP stdio connection and text streaming (2026-12-11)

Status: **PARTIAL — fake ACP path passes; Codex/Claude live direct smoke is BLOCKED until operator-configured adapters and authentication are available.**

### Baseline and scope

Revision 1 requires `forgerust agent run --backend codex|claude`, one ACP stdio session, prompt streaming, completion/error separation and child cleanup. It explicitly excludes ForgeRust MCP/project binding, renderer integration, gateway, resume, overlay and commit approval. No existing Phase 1 report was present before this implementation; this is the initial report.

### Implemented

- Added CLI command:

  ```bash
  forgerust agent run --backend codex --prompt "..."
  forgerust agent run --backend claude --prompt "..."
  ```

- Added `src/cli/commands/agent.rs` with fixed backend mapping:
  - `codex` → executable path from `FORGERUST_CODEX_ACP`.
  - `claude` → executable path from `FORGERUST_CLAUDE_ACP`.
  - Unknown backends are rejected.
  - Executable is never accepted from prompt arguments.
- Launcher uses `tokio::process::Command` directly, never a shell; clears inherited environment and restores only `PATH` for executable lookup. Adapter stderr is not merged into ACP stdout or terminal output.
- Implemented bounded JSON-RPC stdio frames (1 MiB), prompt limit (32 KiB), initialize → session/new → session/prompt flow, session-scoped `agent_message_chunk` text streaming and final prompt response handling.
- Text deltas are printed immediately; raw JSON, credentials and adapter stderr are not printed.
- Added timeout and Ctrl-C cancellation path. Adapter child is killed and reaped on success, protocol error, EOF, timeout or cancellation. The current backend contract does not advertise an ACP cancel request, so cleanup is the enforced fallback.
- No project root, project ID, MCP server, ForgeRust tool, overlay or renderer is passed to the adapter. The current working directory is sent only as the ACP session `cwd`, as required by ACP session creation; no project is implicitly bound.
- Added bilingual function/file documentation and fail-closed unit tests.

### Adapter contract evidence

| Backend/reference | Version/revision | Evidence |
| --- | --- | --- |
| ACP Rust SDK reference | local checkout, package `agent-client-protocol` 5.8.0 | Documentation/reference inspected; not added as a ForgeRust dependency in this revision. |
| `@agentclientprotocol/codex-acp` | local reference package 2.13.0; Codex dependency 0.175.0 | README/source inspected; direct live run not attempted without operator configuration/auth. |
| `@agentclientprotocol/claude-agent-acp` | local reference package; README inspected | Direct live run not attempted without operator configuration/auth. |

The implementation uses the verified JSON-RPC ACP v1-shaped initialize/session/prompt/update contract and remains deliberately independent of adapter-specific credentials or MCP configuration.

### Validation

- `CARGO_INCREMENTAL=0 cargo check --all-targets`: PASS; existing repository warnings only.
- `CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1`: PASS — 2 passed / 0 failed / 0 ignored.
- Fake adapter smoke using a disposable stdio adapter:
  - initialize: PASS;
  - session/new: PASS;
  - two `agent_message_chunk` updates (`hello ` and `world`) appeared before final prompt response: PASS;
  - process exit: PASS;
  - no fake adapter process remained after completion: PASS.
- Missing Codex configuration:
  - `forgerust agent run --backend codex --prompt hello` returns `FORGERUST_CODEX_ACP is required; live backend is not configured`: PASS fail-closed behavior.
- Missing Claude configuration:
  - `forgerust agent run --backend claude --prompt test` returns `FORGERUST_CLAUDE_ACP is required; live backend is not configured`: PASS fail-closed behavior.
- `cargo fmt --all --check` initially identified formatting in the new module; rustfmt output was applied before validation. Subsequent compilation/test path completed successfully; no remote CI run was performed for this revision.
- First local test command encountered the repository's existing rustc incremental `SIGBUS`; rerunning with `CARGO_INCREMENTAL=0` completed successfully. The SIGBUS is not counted as a test pass.

### Acceptance limits

- Codex direct live smoke: **BLOCKED** — no operator-configured `FORGERUST_CODEX_ACP` executable/auth profile was available; no prompt was sent to an external service.
- Claude direct live smoke: **BLOCKED** — no operator-configured `FORGERUST_CLAUDE_ACP` executable/auth profile was available; no prompt was sent to an external service.
- Cancel-with-adapter-acknowledgement: **NOT VERIFIED**; current implementation guarantees child cleanup on Ctrl-C/timeout but does not claim adapter-specific cancel support.
- Safe sandbox/tool disabling: **PARTIAL**. Environment is cleared and no MCP/project configuration is passed, but a full adapter-specific filesystem/shell sandbox profile was not established; therefore live profiles remain blocked.
- ForgeRust MCP tools, project binding, renderer, gateway, overlay and commit approval remain out of scope for Phase 1.
- Phase 1 remains **PARTIAL** as required by the plan; fake transport success does not substitute for two approved live backend smokes.

## Revision 2 — Sửa transport, scratch và guard profile direct (2026-12-11)

Trạng thái: **PARTIAL**. Transport/offline supervision và full local regression đã có bằng chứng mới; hai backend direct chưa đạt gate live. CLI từ chối trước spawn khi chưa có profile isolation/auth được xác minh.

### Tóm tắt báo cáo trước khi cập nhật

Báo cáo trước chỉ có Revision 1: CLI skeleton, adapter mapping, hai unit test và fake smoke; trạng thái PARTIAL, chưa có full aggregate sau source cuối hoặc hai smoke direct. Không có Remote CI cho ACP. Các giới hạn về isolation, auth, descendants và cancel vẫn còn. Giữ nguyên lịch sử trên; các đính chính dưới đây thay thế claim chưa đủ bằng chứng của Revision 1, không xóa kết quả cũ.

### Đính chính Revision 1

- Chuỗi `2025-06-18` trong handshake cũ là phiên bản MCP, không phải ACP v1. Đã sửa thành protocol integer `1` và kiểm tra response trả đúng phiên bản.
- Code cũ chưa lọc session ID thật sự, chưa flush text và chỉ kiểm tra frame size sau khi cấp phát cả dòng. Fixture Revision 1 không đủ để khẳng định đã kiểm chứng ba điều này.
- ACP v1 có `session/cancel` dạng notification; không cần một acknowledgement request riêng. Không suy từ capability field vắng mặt rằng cancel không tồn tại.
- Temp cwd và env_clear không bảo đảm chặn built-in shell/filesystem hoặc cấu hình của adapter. Revision 2 đóng đường live chưa được bảo vệ thay vì tiếp tục cho chạy trong cwd project.
- Không dùng fake smoke cũ để claim đã kết nối thành công Codex/Claude thật.

### Code đã thay đổi

- `src/cli/commands/agent.rs`:
  - Giữ transport JSON-RPC stdio hiện có, không đổi sang SDK chỉ để đổi implementation.
  - ACP protocol 1; client capabilities rỗng; `session/new` truyền `mcpServers=[]`; cwd tiến trình và cwd session cùng trỏ tới scratch rỗng.
  - Giới hạn cấp phát frame 1 MiB trong khi đọc, kể cả frame không có newline; prompt tối đa 32 KiB.
  - Ghép response đúng request ID, kiểm tra JSON-RPC, protocol version, session identity; chỉ render text update đúng session.
  - Chỉ `stopReason=end_turn` mới thành công; EOF, lỗi protocol, cancelled, timeout và backend error không thành success.
  - Lọc control/C1/bidi khỏi text và flush từng delta. Không log raw prompt, JSON, key hoặc stderr adapter.
  - Từ chối permission request bằng cancelled outcome; từ chối client filesystem/terminal capability, không tự approve.
  - Khi hủy/turn timeout sau khi session đã mở: gửi `session/cancel` cho session đó, chờ tối đa 2 giây rồi cleanup. Timeout setup riêng 15 giây.
  - Linux process group riêng, kill group do run sở hữu và reap leader với timeout; không quét/kill process bằng pattern.
  - Operator executable phải là absolute path; public CLI không spawn backend khi chưa có profile direct cưỡng chế isolation/auth. Không có cờ bypass guard hoặc chế độ cho phép arbitrary executable từ prompt.
- `src/modules/files/agent_workspace.rs` và module export:
  - Scratch UUID private 0700 qua FileService trong `.forgerust/tmp/agent-<uuid>`, không dùng system tmp.
  - Từ chối symlink ở scratch parent, không chứa source/config người dùng; đặt HOME/TMPDIR của process fixture vào scratch và xóa sau cleanup, có fallback cho spawn failure.
  - Đây là scratch, **không phải OS sandbox** và không chứng minh marker ở ngoài scratch không truy cập được.
- `src/cli/commands/agent_tests.rs`: 5 unit tests offline chạy literal fake adapter, duplex synchronization, frame/control policy và Linux supervision.
- `tests/agent_acp.rs`: CLI integration test cho cả hai backend, missing config, relative executable, profile refusal và sentinel không lộ.
- `Cargo.toml`/`Cargo.lock`: thêm dependency trực tiếp `libc` để signal đúng process group thuộc launcher.
- Bổ sung bilingual module summary cho dispatcher/commands. Dọn duy nhất khoảng trắng cuối `docs/read-file/report.md` để `git diff --check` sạch, không đổi nội dung/histories.
- Source mutations qua MCP edit workspace/FileService; hậu kiểm `code_search → code_read` cho transport/test. Method FileService `agent_workspace` chưa có symbol index nên `code_read` trả `symbol_not_found`; kiểm tra helper dùng inspection hẹp của file vừa tạo, không claim tool-read PASS cho method đó.

### Contract tham khảo và phiên bản thực tế

| Thành phần | Version / commit tham khảo | Đã chạy hay chỉ đọc |
| --- | --- | --- |
| ACP Rust SDK | 5.8.0; `0a889cc08ee0d0df71810e58da7019241628575e` | Đọc schema/cookbook; xác minh CancelNotification là `session/cancel`; không thêm SDK dependency |
| Codex ACP | 2.13.0; `38a82ceedd351841cf26b6a9d86f808a2fdcf051` | Đọc source/README; chạy `--version` trên artifact local đã có: 2.13.0, không gửi prompt |
| Codex CLI | 0.175.0 | `codex --version` thực tế; chưa chạy direct prompt |
| Claude ACP | 0.117.0; `a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45` | Đọc package/README/source, không tự cài hoặc chạy prompt |
| Claude Code | 2.1.314 | `claude --version` thực tế; thấp hơn yêu cầu 2.1.328 của Claude ACP tham khảo |

Auth từ tài liệu/source: Codex hỗ trợ ChatGPT login hoặc CODEX_API_KEY/OPENAI_API_KEY; Claude source nhận diện ANTHROPIC_API_KEY/OAuth. Đây là **khả năng upstream**, chưa phải auth profile ForgeRust đã tích hợp. Không copy home/login store, không truyền key thật hoặc endpoint/proxy override vào adapter. Không cài adapter, tự đăng nhập, tự nâng Claude hay phát sinh model request trong lượt này.

### Validation trên source cuối

| Gate | Kết quả mới |
| --- | --- |
| `cargo fmt --all --check` | PASS |
| `CARGO_INCREMENTAL=0 cargo check --all-targets` | Exit 0, warning hiện hữu |
| `git diff --check` | PASS sau khi dọn khoảng trắng report cũ |
| `CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1` | Exit 0; **5 passed / 0 failed / 0 ignored**, 132 filtered out |
| `CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1` | Exit 0; **1 passed / 0 failed / 0 ignored** |
| `CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1` | Exit 0; **394 passed / 0 failed / 1 ignored**, 88 suite summaries trong cùng lần chạy |

Full run bao gồm 137 lib tests, CLI ACP và các integration targets khác. Tổng 394 là tổng các suite trong **một** full run, không cộng targeted runs vào aggregate. Test ignored: `migration_up_down_and_atomic_retry` cần `R6_ISOLATED_DATABASE_URL` trỏ tới database fresh riêng; không tính ignored là PASS.

Unit/CLI/full chạy với schema disposable riêng `forgerust_mcp_test_acp_r2_9cea950ab22c43d895e4a32ddd7e7c6d`, cấu hình DATABASE_URL/FORGERUST_DATABASE_URL/test DB URL chỉ trong env của process validation. Chỉ drop schema do lượt này tạo; cleanup exit 0. Không sweep database theo prefix hay xóa database nghiệp vụ.

Operational test logs nằm trong `.forgerust/tmp/acp-r2-final-agent-unit.log`, `acp-r2-final-agent-cli.log`, `acp-r2-final-full.log`; không đưa credential, prompt thật hay transcript model vào report.

### Phạm vi fixture đã chứng minh

- Fake stdio: protocol 1, cwd child bằng cwd session, scratch rỗng, không có MCP server; env ngoài allowlist không được kế thừa.
- Dùng duplex barrier để quan sát delta đã flush **trước** khi producer gửi final response. Không suy streaming chỉ từ output sau exit.
- Bỏ update sai session, từ chối response sai ID, malformed/oversized/no-newline frame, handshake error, permission request, EOF trước completion và timeout.
- Cancel fixture kiểm tra notification không có request ID và đúng session ID; có ca backend trả cancelled và ca không phản hồi phải force cleanup.
- Fixture sinh descendant trong process group được kill; leader được reap và scratch được dọn. Linux có thể giữ descendant dạng zombie tới khi PID 1 reap; test không coi zombie là process còn thực thi, nhưng **không** claim đã có subreaper/cgroup cleanup cho descendants thoát process group bằng setsid.
- CLI thật trong integration tests: thiếu config, executable tương đối và configured path khi chưa có isolation đều fail trước spawn; stdout rỗng, error không có fake credential/prompt/endpoint sentinel.
- Cancellation là future điều khiển trong transport test. Chưa nghiệm thu Ctrl-C OS qua CLI live vì public live entry đang bị chặn; không gọi fixture future là bằng chứng Ctrl-C end-to-end.
- Chưa có test marker bên ngoài bị OS sandbox từ chối; fixture env/cwd không thay cho bằng chứng đó.

### Lần lỗi/gián đoạn trước validation cuối

- Format/check ban đầu fail trong quá trình sửa, bao gồm header đường dẫn do rustfmt stdout chèn nhầm vào source. Đã sửa; source cuối qua fmt/check/full run.
- CLI integration chạy riêng dưới tải compilation lần đầu hết deadline 5 giây; đo một CLI startup mất 9,73 giây. Đã tăng test deadline bounded lên 30 giây; targeted cuối pass trong 0,21 giây và cùng test pass trong full run. Không biến lần timeout đầu thành PASS.
- Một full build trước source cuối được chủ động dừng khi điều chỉnh test deadline, exit -2, chưa có suite summary; schema disposable của lượt đó cleanup exit 0. Kết quả nghiệm thu ở bảng là full run mới sau source cuối.
- Không có SIGBUS trong lượt validation cuối với incremental tắt; SIGBUS Revision 1 vẫn là bằng chứng lịch sử, không lặp lại hay ghi thành PASS.

### Live backend và phần chưa đạt

| Gate | Trạng thái |
| --- | --- |
| Codex direct completion + streaming + cancel trong profile cưỡng chế | **BLOCKED**: chưa có runner/profile filesystem + network direct + credential store cô lập được xác minh |
| Claude direct completion + streaming + cancel | **BLOCKED**: cùng thiếu profile/auth; Claude Code hiện có còn thấp hơn version yêu cầu của adapter tham khảo |
| Missing/bad executable, missing auth, unsupported version, connection lỗi phân loại đầy đủ | **PARTIAL**: có config/absolute-path refusal và generic redacted transport errors; chưa có live executable/version/auth negotiation |
| Marker ngoài workspace không truy cập được | **NOT VERIFIED**; không bypass bằng env_clear/temp cwd |
| Descendants tự tách process group, subreaper/cgroup và Ctrl-C OS live | **NOT VERIFIED** |
| Remote CI cho source ACP hiện tại | **NOT RUN**; chưa commit/push source lượt này |
| MCP/project binding, renderer, gateway, resume, overlay, approval commit | Ngoài phạm vi Revision 2 |

Phase 1 vẫn **PARTIAL** theo Definition of Done: local regression và offline transport đã pass, nhưng hai backend live và enforcement profile chưa đạt. Không bật đường live không được bảo vệ chỉ để đạt smoke. Không build/cài lại CLI global cho source cuối Revision 2; các test CLI sử dụng binary Cargo vừa build. Không claim binary đã cài là bản Revision 2.

## Revision 3 — Hoàn thiện guard direct và phân loại profile (2026-12-11)

Trạng thái: **PARTIAL — guard/profile classification và full local regression pass; live Codex/Claude vẫn BLOCKED vì chưa có runner OS isolation/auth profile được duyệt.**

### Tóm tắt trước khi bổ sung

Revision 1–2 đã có transport ACP v1, scratch .forgerust/tmp, process-group cleanup fixture, cancel notification, frame/session guards, 5 unit tests, 1 CLI integration test và full serial run Revision 2 đạt 394/0/1. Các live backend, OS marker isolation, detached descendants, Ctrl-C live và Remote CI vẫn chưa được nghiệm thu. Không lặp lại các số liệu đó như evidence mới; Revision 3 chỉ bổ sung guard classification và chạy lại các gate cần thiết.

### Code Revision 3

- Thêm DirectProfile trong src/cli/commands/agent.rs để kiểm tra trước spawn:
  - thiếu FORGERUST_AGENT_ISOLATION=verified hoặc FORGERUST_AGENT_AUTH_REF=verified trả profile_unavailable;
  - chỉ nhận backend codex/claude và executable absolute;
  - Claude có FORGERUST_CLAUDE_CODE_VERSION dưới 2.1.328 trả unsupported_version trước spawn;
  - kể cả khi hai env profile đặt verified, runner implementation vẫn trả profile_unavailable; không có cờ bypass.
- Thêm version_at_least bounded, không log path, token hoặc credential.
- Giữ nguyên không tự spawn live adapter khi chưa có runner cưỡng chế; không tự đăng nhập, nâng Claude, tải adapter hoặc gửi prompt.
- Sửa CLI integration assertion theo error code profile_unavailable, không phụ thuộc wording cũ.
- Source Rust/test vẫn có bilingual module/function comments; hậu kiểm source cuối qua code_search → code_read cho execute, supervised, prompt_updates và test cancel. agent_workspace là helper mới không có symbol index, nên chỉ ghi fallback inspection.

### Contract/version evidence

- Codex CLI thực tế: 0.175.0.
- Codex ACP local reference: 2.13.0, commit 38a82ceedd351841cf26b6a9d86f808a2fdcf051.
- Claude Code thực tế: 2.1.314.
- Claude ACP local reference: 0.117.0, yêu cầu Claude Code tối thiểu 2.1.328; hiện tại được phân loại unsupported_version nếu operator truyền version evidence thấp hơn.
- ACP Rust SDK reference: 5.8.0, commit 0a889cc08ee0d0df71810e58da7019241628575e.
- Không có live adapter invocation, auth handshake, endpoint request hoặc prompt external trong Revision 3.

### Validation trên source cuối

| Gate | Kết quả |
| --- | --- |
| cargo fmt --all --check | PASS |
| CARGO_INCREMENTAL=0 cargo check --all-targets | PASS, warning hiện hữu |
| git diff --check | PASS |
| CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1 | PASS — 5 passed / 0 failed / 0 ignored |
| CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1 | PASS — 1 passed / 0 failed / 0 ignored |
| CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1 | Exit 0 — 394 passed / 0 failed / 1 ignored, 88 summaries |
| Disposable schema | forgerust_mcp_test_acp_r3_uuid do chính lượt chạy tạo; chỉ schema này bị drop; cleanup exit 0 |

Full aggregate Revision 3 không cộng targeted counts vào tổng. Test ignored vẫn là migration_up_down_and_atomic_retry, cần R6_ISOLATED_DATABASE_URL; không tính ignored là PASS.

### Guard/blocked acceptance

- Missing backend config: fail closed.
- Relative executable: fail closed.
- Configured absolute executable without verified profile: profile_unavailable, no child spawn.
- Claude version evidence dưới 2.1.328: unsupported_version, no child spawn.
- Verified env markers alone: vẫn profile_unavailable vì chưa có runner implementation; không coi env là sandbox proof.
- Sentinel prompt/endpoint/credential không xuất hiện trong stderr/stdout của CLI integration.
- Codex direct completion/stream/cancel: BLOCKED.
- Claude direct completion/stream/cancel: BLOCKED và binary hiện tại dưới minimum adapter reference.
- OS-level marker denial, subreaper/cgroup detached-session cleanup và Ctrl-C qua CLI live: NOT VERIFIED.
- Remote CI cho source ACP Revision 3: NOT RUN; chưa commit/push.
- MCP/project binding, renderer, gateway, resume, overlay và approval commit: ngoài phạm vi Phase 1.

Phase 1 tiếp tục PARTIAL đúng Definition of Done. Revision 3 đã đóng việc phân loại và chặn fail-closed, nhưng không giả lập live evidence bằng env marker/cwd tạm và không mở đường chạy host không an toàn.

## Revision 4 — Chốt boundary FileService và profile text-only (2026-12-11)

Trạng thái: **PARTIAL — text-only direct profile được định nghĩa và fail-closed; không mở live adapter vì chưa có capability evidence/runner isolation/auth profile.**

### Tóm tắt trước khi bổ sung

Revision 1–3 đã triển khai transport ACP v1, scratch rỗng, cancel/cleanup fixture, profile classification và full aggregate Revision 3 đạt 394 passed / 0 failed / 1 ignored. FileService chỉ bảo vệ tool ForgeRust theo project boundary, chưa phải sandbox cho process ACP. Live Codex/Claude, OS marker denial, detached process cleanup và Remote CI vẫn chưa đạt. Không lặp lại full aggregate như test mới của Revision 4.

### Quyết định và code

- Giữ DirectProfile fail-closed, không thêm bypass hoặc cờ nhận executable/endpoint/key từ prompt.
- Định danh profile rõ là direct_text_only; lỗi trả profile_unavailable[direct_text_only] khi thiếu profile hoặc runner.
- direct_text_only không cấp MCP, project ID/root, EditWorkspace, filesystem/shell/terminal tool hay permission approval. Cwd scratch và env allowlist chỉ là giảm phạm vi, không được gọi là OS sandbox.
- FileService boundary không bị dùng sai mục đích: FileService bảo vệ file_read/code_read/code_search/code_grep và thao tác project; adapter process ngoài vẫn phải có runner isolation riêng trước khi live.
- Claude version guard Revision 3 vẫn giữ: evidence dưới 2.1.328 trả unsupported_version; binary local 2.1.314 chưa đạt yêu cầu adapter reference.
- Giữ ACP protocol/session/frame/cancel/cleanup transport và test offline đã pass; không mở Phase 2 MCP hoặc Phase 5 renderer.

### Validation mới trên source cuối

| Gate | Kết quả |
| --- | --- |
| cargo fmt --all --check | PASS |
| CARGO_INCREMENTAL=0 cargo check --all-targets | PASS, warning hiện hữu |
| git diff --check | PASS |
| CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1 | PASS — 5 passed / 0 failed / 0 ignored |
| CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1 | PASS — 1 passed / 0 failed / 0 ignored |
| Full aggregate | Không chạy lại Revision 4 vì chỉ đổi error/profile label; bằng chứng gần nhất Revision 3: 394 passed / 0 failed / 1 ignored, exit 0, 88 summaries |

Không có live prompt, endpoint request, auth handshake, remote CI hoặc marker OS test trong lượt này. Không commit/push nguồn.

### Acceptance

- Offline/fake stream/cancel/cleanup: giữ PASS từ Revision 2–3.
- Direct text-only profile: guard có tên và fail-closed, PASS qua CLI integration.
- FileService/project scope: boundary giữ đúng phạm vi; không claim sandbox ACP.
- Codex live: BLOCKED vì thiếu runner isolation/auth profile được duyệt.
- Claude live: BLOCKED/unsupported_version vì thiếu profile và Claude Code 2.1.314 < 2.1.328.
- OS-level sandbox, detached-session/subreaper/cgroup cleanup và Ctrl-C live: NOT VERIFIED.
- Remote CI Revision 4: NOT RUN.

Phase 1 vẫn PARTIAL đúng Definition of Done. Revision 4 hoàn tất chốt boundary và profile text-only an toàn; live chỉ mở khi có runner isolation, auth và capability evidence thật.

## Revision 5 — Hướng dẫn nối ACP vào MCP ForgeRust (2026-12-11)

Trạng thái: **PARTIAL — policy/model ForgeRust-bound MCP đã được thêm và kiểm thử offline; chưa có live ACP adapter hoặc adapter-specific MCP contract evidence.**

### Tóm tắt report trước khi bổ sung

Revision 1–4 đã hoàn tất transport ACP v1, scratch/cleanup, cancel/frame/session guards, profile `direct_text_only` fail-closed và full aggregate gần nhất 394 passed / 0 failed / 1 ignored. FileService chỉ bảo vệ các ForgeRust tools, không phải OS sandbox cho adapter. Codex/Claude live, MCP config injection theo adapter, runner isolation/auth và Remote CI vẫn chưa đạt. Revision 5 không nâng các bằng chứng offline thành live capability.

### Code Revision 5

- Thêm `ForgeRustMcpConfig` trong `src/cli/commands/agent.rs` làm model policy nội bộ:
  - session handle opaque bounded, chỉ ký tự an toàn;
  - server name duy nhất là `forgerust`;
  - allowlist duy nhất: `file_read`, `code_read`, `code_search`, `code_grep`;
  - server name ngoài `forgerust` bị từ chối.
- Không nhận command, endpoint, URL, project ID, root, workspace ID, transaction ID, key hoặc server definition tùy ý từ prompt.
- Giữ `direct_text_only` riêng cho fixture transport với MCP rỗng. Model `ForgeRustMcpConfig` chỉ là policy/contract preparation; chưa được dùng để tự đoán JSON schema `mcpServers` của Codex hay Claude.
- Không thêm MCP server thứ hai, không merge user/project MCP config, không bypass registry hoặc FileService.
- Thêm test offline chứng minh server duy nhất, tool allowlist và external server bị từ chối.
- Giữ live profile `forgerust_mcp` ở `profile_unavailable`; chưa spawn adapter khi chưa xác minh transport MCP adapter-specific, auth/session handle và runner isolation.

### Contract evidence

- Đã đọc lại source/reference ACP Rust SDK 5.8.0, Codex ACP 2.13.0 và Claude ACP 0.117.0.
- Không hard-code cùng một `mcpServers` JSON cho Codex/Claude. Vị trí truyền MCP definition, config discovery, tool listing và permission contract cần adapter-specific evidence trước khi nối production.
- Không tự cài adapter, đăng nhập, gửi prompt model, dùng endpoint/gateway hoặc truyền secret.

### Validation mới

| Gate | Kết quả |
| --- | --- |
| `cargo fmt --all --check` | PASS sau rustfmt source cuối |
| `CARGO_INCREMENTAL=0 cargo check --all-targets` | PASS; warning hiện hữu, thêm dead-code warning cho policy chuẩn bị dùng ở integration sau |
| `CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1` | PASS — 5 passed / 0 failed / 0 ignored |
| `CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1` | PASS — 1 passed / 0 failed / 0 ignored |
| `git diff --check` | PASS |
| Full aggregate | Không chạy lại Revision 5; full aggregate gần nhất Revision 3 là 394 passed / 0 failed / 1 ignored, exit 0 |

### Acceptance và giới hạn

- Policy ForgeRust MCP duy nhất: **PASS offline/unit**.
- Adapter-specific `mcpServers` injection Codex: **NOT VERIFIED**.
- Adapter-specific `mcpServers` injection Claude: **NOT VERIFIED**.
- ForgeRust MCP session thực được tạo/bind server-side: **NOT IMPLEMENTED**.
- `tools/list` live chỉ chứa ForgeRust allowlist: **NOT VERIFIED**.
- External MCP denial live: **NOT VERIFIED**.
- FileService/EditWorkspace/approval qua ACP: **NOT VERIFIED**, vẫn do MCP standalone hiện có bảo vệ.
- MCP child/endpoint lifecycle gắn với ACP live: **NOT VERIFIED**.
- Codex live và Claude live: **BLOCKED** bởi runner isolation/auth/version/capability profile.
- Remote CI Revision 5: **NOT RUN**.

Phase 1 vẫn **PARTIAL** đúng Definition of Done. Revision 5 chốt policy server ForgeRust duy nhất và allowlist offline, không giả nhận là đã tích hợp live MCP vào Codex/Claude. FileService tiếp tục là boundary của ForgeRust tools, không phải sandbox process ACP.

## Revision 6 — MCP session thật trong supervisor ACP (2026-12-11)

Trạng thái: **PARTIAL — đã triển khai và kiểm thử lifecycle MCP đọc thật bằng adapter ACP offline; chưa nghiệm thu Codex/Claude live hoặc external-discovery isolation.**

### Tóm tắt report trước khi bổ sung

Revision 1–5 đều giữ PARTIAL. Transport ACP v1, scratch FileService, stream/filter/cancel và process-group cleanup đã có; full aggregate gần nhất được ghi ở Revision 3 là 394 passed / 0 failed / 1 ignored. Revision 4–5 chỉ chạy targeted 5 unit + 1 CLI test, không có full run mới. Revision 5 mới chuẩn bị policy/model, chưa tạo MCP endpoint hoặc client thật; MCP injection theo backend, external discovery denial, live auth/isolation và Remote CI chưa đạt. Giữ nguyên lịch sử; không dùng số liệu cũ làm evidence Revision 6.

### Implementation mới

- `src/modules/mcp/agent_session.rs`: thay placeholder bằng `BoundMcpSession` sở hữu listener loopback riêng, credential opaque 64 ký tự hex sinh từ hai UUID, hạn tối đa 600 giây, task và tín hiệu shutdown. Một connection đã xác thực duy nhất; auth timeout 3 giây, giới hạn frame 64 KiB trong lúc đọc. Credential sai không được chiếm session; TTL và close/Drop thu hồi endpoint.
- Context project đến từ host/library, không đến từ prompt. Kiểm tra metadata project qua FileService và đối chiếu id/root với bản ghi DB trước khi mở endpoint.
- `src/modules/mcp/server.rs`: tạo `Session` hiện có với snapshot `ToolRegistry` persistent và project policy. Catalog là giao của registry visibility với `file_read/code_read/code_search/code_grep`. Request đi qua `handle_request → admit_tool → run_tool → FileService`, không tạo implementation tool thứ hai.
- Từ chối arguments override `project_id/workspace_id/transaction_id`. Các tool ghi, `edit_commit` và tool ngoài allowlist bị từ chối ở admission, không chỉ bị ẩn khỏi catalog.
- Builder Codex và Claude có entry riêng, cùng phát declaration stdio ACP v1 đã đối chiếu source: name/command/args/env-array; stdio v1 không có field `type`. Chỉ có server `forgerust`, bridge command cố định; endpoint/token qua env trong cấu hình memory, không qua argv/prompt/file cấu hình.
- `src/cli/command.rs`, `src/cli/dispatcher.rs`: hidden command `agent-mcp-bridge` nối stdio với endpoint host cấp. Bridge chỉ nhận token/địa chỉ loopback, không nhận DB/provider credential từ supervisor; lỗi CLI được redact.
- `src/cli/commands/agent.rs`: `supervised_bound` nối MCP declaration vào `session/new`, dùng chung transport, scratch và process supervisor ACP hiện có. Chỉ gửi prompt sau khi endpoint quan sát được client xác thực lấy catalog. Không fallback sang MCP rỗng nếu setup không đạt. Sau success/error/EOF/timeout/cancel/spawn failure đều gọi MCP cleanup.
- MCP close chờ task tối đa 3 giây; nếu timeout thì abort và thu task. Drop thu hồi endpoint khi setup/future bị hủy. Không claim cơ chế này thay OS sandbox hoặc bảo đảm reap descendant tự tách process group.
- Code Rust mới/sửa có file summary và function comments Anh/Việt. Scratch/log thuộc `.forgerust/tmp`; không tạo setting global hoặc sửa database nghiệp vụ.

### Contract evidence và giới hạn riêng từng adapter

| Backend | Source reference | Kết luận có bằng chứng |
| --- | --- | --- |
| Codex ACP | 2.13.0, commit `38a82ceedd351841cf26b6a9d86f808a2fdcf051`; `McpServerConfig.ts::normalizeMcpServer`, `CodexAcpClient.ts::createSessionConfig` | Nhận declaration stdio v1 trong `session/new.mcpServers`. Source còn đọc/merge MCP config; injection một server chưa chứng minh chỉ có một server thực. |
| Claude ACP | 0.117.0, commit `a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45`; `src/v1/acp-agent.ts`, `mcp-servers.ts`, `claude-cli.ts` | Có stdio declaration nhưng còn settingSources user/project/local, đường merge `_meta` và managed-policy behavior. Chưa có runner cưỡng chế isolation đã được nghiệm thu. |

Commit reference được đối chiếu bằng Git. Không suy hai adapter tương thích chỉ vì schema stdio giống nhau. Test offline bên dưới là một literal fixture lặp qua hai builder, **không phải hai contract/live adapter tests độc lập**.

Public `agent run` vẫn fail-closed qua DirectProfile; `supervised_bound` là library orchestration cho host tin cậy và test, **chưa được mở thành CLI live runner**. Không có cờ bypass và không tự gửi prompt model. Claude Code 2.1.314 < 2.1.328 là evidence version đã ghi ở revision trước, không đo lại thành live evidence trong lượt này.

### Fixture production-bound MCP

`tests/agent_mcp.rs` dùng schema MariaDB disposable, project A/B và FileService:

- Literal fake ACP adapter nhận exactly one declaration, spawn Cargo binary `forgerust agent-mcp-bridge`, initialize MCP và gọi `tools/list` thực.
- Catalog đúng bốn reader; gọi `write_file/edit_commit/skills_discover` bị từ chối.
- `file_read` trả bytes project A từ disk qua FileService; override project bị từ chối và file thật giữ nguyên.
- Token của session A không xác thực được endpoint project B; session hết hạn không dựng được declaration.
- Sau completed/error/EOF/timeout/cancel/spawn failure, endpoint không còn nhận connection.
- Adapter trả sessionId nhưng bỏ qua MCP bị host từ chối trước prompt.
- Env bridge do fixture cấp chỉ gồm PATH và hai biến endpoint/token; không cấp DB/provider credential. Đây không phải evidence về config discovery hoặc môi trường của adapter upstream thật.
- Staged edits chưa bật; không claim overlay mutation/commit approval PASS. Read-only admission từ chối commit hoàn toàn.

### Validation trên source cuối

| Gate | Kết quả mới |
| --- | --- |
| `cargo fmt --all --check` | Exit 0 |
| `CARGO_INCREMENTAL=0 cargo check --all-targets` | Exit 0; warnings hiện hữu |
| `git diff --check` | Exit 0 |
| `CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1` | Exit 0; **5 passed / 0 failed / 0 ignored** |
| `CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1` | Exit 0; **1 passed / 0 failed / 0 ignored** |
| `CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1` | Exit 0; **1 passed / 0 failed / 0 ignored**, 17,56 giây |
| `CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1` | Exit 0; **395 passed / 0 failed / 1 ignored**, 89 summaries trong một full run mới |
| Schema cleanup | PASS; chỉ DROP schema outer do harness lượt này tạo; fixture con tự cleanup schema riêng |

Các gate trên chạy tuần tự sau source cuối. Không cộng targeted counts vào full aggregate. Ignored: `migration_up_down_and_atomic_retry`, cần `R6_ISOLATED_DATABASE_URL` tới database fresh riêng; không tính là PASS.

Logs: `.forgerust/tmp/acp-r6-final-{fmt,check,diff,agent-unit,agent-cli,agent-mcp,full}.log`. DB URLs chỉ được override trong env subprocess validation; không sửa .env/config global hoặc quét/drop schema theo prefix.

Lượt targeted trước readiness hardening cũng đạt 5 unit + 1 CLI + 1 MCP nhưng không dùng làm evidence source cuối. Một check trung gian phát hiện thiếu tham số `bound` khi refactor và một fmt check phát hiện formatting; đã sửa và chạy lại toàn bộ các gate trên. Không chuyển lỗi trung gian thành PASS.

Navigation sử dụng `code_search → code_read` cho server admission và supervisor. `verify_ready` chưa có symbol index (`symbol_not_found`), nên đọc lại chính file đã định vị bằng MCP `file_read`; mutation vẫn qua edit workspace/FileService và checksum guard.

### Acceptance còn thiếu

- **PASS local/offline:** endpoint MCP thật, host-bound project identity, registry admission/read allowlist, FileService read, cross-session credential rejection, expiry, MCP readiness guard và cleanup các nhánh fixture.
- **NOT VERIFIED:** Codex contract fixture độc lập dùng adapter thật; Claude contract fixture độc lập dùng adapter thật; chặn external/user/project MCP discovery bằng runner chính thức; live tool listing/read/cancel.
- **BLOCKED live:** chưa có runner isolation/auth profile được nghiệm thu; không mở profile chỉ từ env marker. Claude version prerequisite gần nhất còn không đạt.
- **Chưa triển khai, optional theo R6:** staged edit tools và host-approved commit flow. Không cho edit_commit chạy tự động.
- **NOT VERIFIED:** detached descendants/subreaper/cgroup, Ctrl-C qua CLI live và bridge PID/reap assertions riêng. Endpoint refusal cùng process supervisor fixture không thay bằng chứng tất cả các trường hợp orphan.
- **Remote CI: NOT RUN** cho source Revision 6; lượt này không commit/push hay cài binary global.

Revision 6 đã đi từ policy placeholder sang MCP client/server thật trong offline ACP orchestration, nhưng chưa đạt Definition of Done toàn bộ do thiếu adapter-specific isolation/live gates. Không đánh dấu Phase 1 COMPLETED.

## Revision 7 — Củng cố nghiệm thu ACP → MCP read-only (2026-12-11)

Trạng thái: **PARTIAL toàn Phase 1**. Các kết quả read-only dưới đây là local/offline với MCP ForgeRust thật; không phải Codex/Claude live, OS isolation hoặc remote CI.

### Tóm tắt báo cáo trước khi bổ sung

Revision 1–5 có ACP v1, FileService scratch, streaming/cancel/cleanup và profile guard; các claim ban đầu đã được đính chính ở Revision 2. Revision 6 đã thêm BoundMcpSession, MCP bridge thật, registry/FileService admission và readiness; targeted 5 unit + 1 CLI + 1 MCP và full aggregate 395 passed / 0 failed / 1 ignored. Phase 1 vẫn PARTIAL vì chưa có adapter-specific contract fixture độc lập, external-discovery isolation, live backend, staged-edit approval hoặc remote CI. Revision 7 giữ nguyên toàn bộ lịch sử và chỉ bổ sung evidence mới, không dùng số liệu Revision 6 như validation hiện tại.

### Code mới và boundary

- `src/modules/mcp/agent_session.rs`:
  - Giữ listener loopback riêng, token opaque, single authenticated connection và registry-derived snapshot.
  - Kiểm tra catalog bốn reader trước khi mở endpoint; không dựng schema/catalog thứ hai. Policy ẩn/disable một reader làm profile không khả dụng, không tự mở rộng quyền hoặc fallback.
  - Readiness yêu cầu MCP initialize trước tools/list; catalog thiếu/thừa/trùng tên hoặc JSON-RPC sai bị từ chối.
  - Frame 64 KiB, encoded response tối đa 1 MiB; timeout đọc request và handler 30 giây, auth timeout 3 giây, TTL session tối đa 600 giây. Response quá lớn đóng endpoint trước khi gửi payload đó. Giới hạn response áp dụng sau serialize, không claim giới hạn heap tuyệt đối của domain handler.
  - `close(&mut self)` bounded và gọi lặp an toàn, kể cả sau lần đầu đã thu task lỗi. Drop abort task/thu hồi listener; wait_closed cho supervisor quan sát MCP kết thúc.
  - Kiểm tra declaration đúng một server và phải khớp toàn bộ cấu hình host sinh ra. Server name/command/args/env bị sửa hoặc thêm server đều bị deny; điều này không chứng minh upstream không tự discovery.
- `src/modules/mcp/server.rs`:
  - Từ chối root/project/workspace/transaction override và command/endpoint/server/approval/credential fields trước handler.
  - Arguments tối đa 32 KiB; errors dùng mã đã lọc, không echo path/token/arguments.
  - Vẫn dispatch qua handle_request/admit_tool/run_tool và FileService; không mở tool mutation.
- `src/cli/commands/agent.rs`:
  - Trước spawn kiểm tra declaration chính xác; không fallback MCP rỗng.
  - MCP đóng khi prompt còn chạy trả `mcp_unavailable`, rồi đi chung đường cancel/cleanup.
  - Ưu tiên response ACP đã sẵn sàng để giữ kết quả protocol/completion khi endpoint cùng đóng.
  - Thứ tự cleanup: signal dừng group adapter/bridge sở hữu → đóng/thu task MCP → reap leader → dọn scratch. Vẫn thử reap nếu MCP task trả lỗi; wrapper close lại là no-op.
  - Chỉ ghi metadata `server=forgerust/status=cleanup_completed`; không log prompt, token, raw stderr, source hoặc tool JSON.
- `tests/agent_mcp.rs`: mở rộng fixture hiện có và thêm hai integration tests riêng cho negative endpoint và bốn reader trên hai project.

Public `agent run` vẫn giữ DirectProfile guard. Library orchestration nhận context/executable từ host tin cậy; chưa phải CLI live runner đã được cấp quyền.

### Evidence read-only và negative matrix

| Nhóm | Evidence local mới |
| --- | --- |
| Policy/declaration | Exactly one server; reject server name, command, args, env thay đổi hoặc list rỗng/thêm server |
| Authentication | Token rỗng/sai format bị deny; client im lặng hết auth timeout; client hợp lệ vẫn kết nối được sau probe sai; credential A không authenticate endpoint B |
| Single use/revocation | Connection thứ hai không được phục vụ khi connection đầu sở hữu; sau EOF không reconnect được; expiry, Drop lúc auth pending và close hai lần |
| Protocol/limits | JSON sai, frame quá giới hạn không newline, oversized args bị từ chối; malformed token/catalog và oversized response có unit evidence riêng |
| Readiness | tools/list trước initialize không làm ready; adapter không mở MCP bị chặn trước prompt |
| Admission | Direct calls tới write_file/edit_begin/edit_commit, shell/terminal và tool ngoài reader bị deny; scope override bị deny trên cả bốn reader |
| FileService | file_read thành công; traversal, absolute path và missing file bị deny bằng lỗi không echo path thử nghiệm |
| Index/search | Source A/B được ghi qua FileService, parse_scanned_file → replace_file; code_search A trả symbol A, code_read đọc theo symbol/checksum đó; search/grep không trả symbol/nội dung riêng của B |
| Lifecycle | Completion, backend error, ACP EOF, MCP EOF/bridge exit, protocol error, timeout, cancel, spawn failure và skip-MCP đều đi cleanup; endpoint không còn nhận connection |

Fixture index chỉ cập nhật readiness metadata sau parser/index production; không chèn symbol/graph relation giả bằng SQL.

Lần test trung gian phát hiện race: ACP EOF và MCP EOF cùng xảy ra nên fixture đòi lỗi ACP nhưng nhận mcp_unavailable. Hai test reader/auth đã pass trong lần đó; lifecycle fail, full chưa chạy. Đã tách thứ tự đóng của fixture và ưu tiên ACP frame đã sẵn sàng; các gate source cuối bên dưới mới là evidence nghiệm thu. Không ghi lần lỗi đó thành PASS.

### Codex và Claude — tách contract/live

| Backend | Probe thực tế lượt này | Contract fixture độc lập | Live/discovery |
| --- | --- | --- | --- |
| Codex | `codex --version`: exit 0, CLI 0.175.0 | **NOT VERIFIED**; fixture chung qua hai builder không tính là Codex upstream test | **BLOCKED/NOT VERIFIED**: chưa có profile isolation/auth/consent chi phí được xác minh; chưa chứng minh disable user/project discovery |
| Claude | `claude --version`: exit 0, Code 2.1.314 | **NOT VERIFIED**; chưa chạy adapter Claude ACP thật | **UNSUPPORTED prerequisite/BLOCKED**: Code dưới minimum reference 2.1.328; không upgrade hoặc bỏ guard; discovery/managed policy chưa nghiệm thu |

Reference contract từ Revision 6 vẫn là Codex ACP 2.13.0 commit `38a82ceedd351841cf26b6a9d86f808a2fdcf051` và Claude ACP 0.117.0 commit `a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45`. Không gọi probe CLI là probe version ACP adapter hoặc live prompt. Không gửi model prompt, source, diff, key hoặc credential; không tự copy login/config home.

ForgeRust declaration validator chặn config ngoài ở boundary host. Chưa có evidence MCP bẫy trong config user/project không được adapter upstream khởi chạy; không đồng nhất hai kết luận này.

### Staged-edit seam

Chỉ giữ thiết kế, **chưa mở write tools**. Session MCP hiện có tiếp tục sở hữu EditWorkspace; phiên ACP mặc định không có edit_begin/write/edit_commit trong snapshot. Bước sau phải cho stage vào workspace của trusted session, xem status/diff, giữ file thật không đổi trước commit và lấy approval từ host state ngoài tool arguments. Commit dùng journal/transaction/FileService hiện có; không dùng permission ACP làm approval. Cleanup mặc định của profile hiện tại bỏ Session; không có staged changes vì mutation bị deny. Overlay/approval E2E vẫn **NOT IMPLEMENTED/NOT VERIFIED**.

### Validation source cuối

| Gate chạy tuần tự sau source cuối | Kết quả |
| --- | --- |
| `cargo fmt --all --check` | Exit 0 |
| `CARGO_INCREMENTAL=0 cargo check --all-targets` | Exit 0; warnings hiện hữu |
| `git diff --check` | Exit 0 |
| `CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1` | Exit 0; **7 passed / 0 failed / 0 ignored** |
| `CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1` | Exit 0; **1 passed / 0 failed / 0 ignored** |
| `CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1` | Exit 0; **3 passed / 0 failed / 0 ignored**, 26,38 giây |
| `CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1` | Exit 0; **399 passed / 0 failed / 1 ignored**, 89 summaries trong một full run mới |
| Disposable schema cleanup | PASS; outer schema do lượt chạy tạo được drop chính xác; fixture con tự cleanup schema riêng |

Full aggregate không cộng targeted tests. Test ignored: `migration_up_down_and_atomic_retry`, cần `R6_ISOLATED_DATABASE_URL` trỏ database fresh riêng; không tính là PASS.

Logs: `.forgerust/tmp/acp-r7-final-{fmt,check,diff,agent-unit,agent-cli,agent-mcp,full}.log`. Harness override DB env cho subprocess, chỉ CREATE/DROP tên schema UUID sở hữu; không xóa theo prefix hoặc sửa config global.

### Source evidence

Các checksum được đọc qua FileService và kiểm tra lại sau source change:

- `src/modules/mcp/agent_session.rs`: `sha256:d39f3f6be18488b49ad9c3f208bf7a603c65865cf3bb46a5e02940da66019e4d`.
- `src/modules/mcp/server.rs`: `sha256:08ceea49a2baed7b8f9aa3142dd3f6897fc23cb84ea2dabb5031e6cf5e25eaa1`.
- `src/cli/commands/agent.rs`: `sha256:8d23fcd2039b0182b4873c061f54947e03c98b65ecaa340a27c2d056178d6e35`.
- `tests/agent_mcp.rs`: `sha256:8228574bea19697bc31aec52d9d6528fccbb48d34c55e5626211cc43421d2f1b`.

Navigation dùng code_search → code_read cho admission, supervisor, cleanup và index-test; đọc file đầy đủ/line định vị qua file_read khi cần sửa. Source/report mutations qua MCP EditWorkspace/FileService, có checksum guard. Không sửa setting global, không build/cài CLI global, không commit/push trong lượt này.

### Acceptance và giới hạn

- **Read-only local matrix: PASS trong phạm vi đã liệt kê**, với fixture ACP offline + endpoint/bridge MCP thật, cả bốn reader project-scoped và full regression source cuối.
- **Contract fixture Codex riêng: NOT VERIFIED; contract fixture Claude riêng: NOT VERIFIED**. Giữ fail-closed, không dùng hai lần chạy fixture chung để claim compatibility độc lập.
- **Live Codex/Claude và external-discovery isolation: BLOCKED/NOT VERIFIED** theo bảng trên. Chưa đủ nghiệm thu live hoặc toàn Phase 1.

- Dedicated MCP symlink attack, full supervisor future-abort, detached descendants/subreaper/cgroup và OS Ctrl-C live: **NOT VERIFIED** trong matrix mới; không suy từ FileService traversal hoặc Drop endpoint.
- Kiểm tra malformed catalog/oversized response là unit test production helper, không giả nhận MCP server thật đã phát response sai.
- Không coi forced group stop là chứng minh adapter đã reap mọi descendant; không claim OS sandbox từ env_clear/scratch.
- Remote CI: **NOT RUN**, không có exact remote SHA/run cho Revision 7.
- Phase 1 tiếp tục **PARTIAL**, theo chính DoD Revision 7; contract/live/isolation thiếu được ghi riêng, không thay bằng fixture PASS.


## Revision 8 — Session-owned staged edits và approval host riêng (2026-12-11)

Trạng thái: **PARTIAL toàn Phase 1**; nghiệm thu staged local được ghi riêng theo bảng validation. Không mở CLI/live Codex/Claude và không dùng fixture làm bằng chứng external-discovery hoặc OS sandbox.

### Tóm tắt report trước khi bổ sung

Revision 1–6 đã có transport ACP, FileService scratch, supervision/cancel, registry và bound MCP bridge; Revision 7 đã củng cố read-only admission, TTL/frame/argument/response limits, scope guards, cleanup và cả bốn reader trên hai project. Validation gần nhất Revision 7 là 7 unit / 1 CLI / 3 MCP tests; full 399 passed / 0 failed / 1 ignored. Write tools khi đó bị deny, staged-edit/approval chỉ là seam thiết kế. Contract fixture upstream riêng, live Codex/Claude, external discovery isolation, OS isolation và remote CI vẫn chưa đạt. Giữ nguyên lịch sử; kết quả dưới đây là run mới sau source Revision 8.

### Code và trách nhiệm file

- **Thêm `src/modules/mcp/agent_edits.rs`**:
  - `HostEditControl` giữ context host của đúng một Session: project, workspace opaque, UUID session, FileService/pool, TTL, gate tuần tự và approval slot.
  - `review()` tạo diff đã kiểm tra base qua FileService; fingerprint đầy đủ từ generation và danh sách path/type/base checksum/staged checksum đã sắp xếp. Review bị truncate không được approve.
  - `approve(review, ttl)` là lời gọi rõ ràng từ host code đã xác thực operator, không phải MCP tool. Chỉ duyệt snapshot còn đúng session/project/workspace/generation/fingerprint, TTL > 0 và tối đa 120 giây.
  - `HostApproval` có fields private, không Serialize/Deserialize/Clone, không đưa vào MCP args/declaration/env/argv. Mỗi approval có nonce do host service giữ; attempt consume slot một lần, grant mới supersede grant cũ; invalid/expired attempt yêu cầu review/approval mới.
  - `commit(approval)` kiểm tra owner/expiry/nonce/current snapshot dưới host-agent gate, gọi `EditWorkspace::commit_expected → FileService::commit_workspace`, sau đó dispatch production receipt cho invalidation/index jobs. Trả durable receipt và `post_processing_pending`; không gọi disk success là index đã hoàn tất.
  - `discard()` và revoke bỏ pending RAM/approval; không có implicit commit. Context hết TTL/đóng bị deny. Host embedding phải xác thực operator trước khi cấp profile hoặc gọi approve; API này không phải login/RBAC UI mới.
- **Sửa `src/modules/tools/edit_overlay.rs`**:
  - Thêm `commit_expected` và helper `commit_generation`: kiểm tra expected generation dưới cùng write lock với Active → Committing; chặn race sau review.
  - Commit cũ giữ API/behavior, cùng đi production journal path; optimistic base checksum vẫn do FileService cưỡng chế.
  - Giữ quota production 256 file / 32 MiB tổng / 8 MiB từng file. Unit matrix kiểm tra file-count, tổng bytes và per-file quota không publish candidate một phần.
- **Sửa `src/modules/mcp/server.rs`**:
  - Profile reader giữ nguyên bốn tool. Profile staged chỉ thêm edit_begin/edit_status/edit_diff/edit_file/write_file/delete_file/apply_patch từ registry snapshot và visibility hiện có.
  - Workspace tạo trong Session production và bind opaque ID server-side; edit_begin idempotent riêng trong ACP nhưng vẫn qua registry/schema admission.
  - Read-only gọi staged tool trả capability_denied; edit_commit/edit_discard không có agent path trong profile staged. Approval chỉ qua host control.
  - Scope/root/workspace/transaction/approval/command/credential override vẫn bị từ chối trước handler. Stage thành công thêm outcome=staged_success; status Active không được diễn giải thành disk commit.
- **Sửa `src/modules/mcp/agent_session.rs`**:
  - Reader mặc định không nâng quyền. `create_staged` là library API cho trusted embedding host, trả bound endpoint và host control; agent không chọn profile bằng prompt/tool.
  - Exact catalog staged gồm 11 tool; thiếu/ẩn tool theo visibility làm profile fail closed. Không mở tool commit hoặc server ngoài registry.
  - Host review/approve/commit/discard và MCP calls dùng chung gate, không để stage xen vào khoảng review-final-check/commit.
  - Endpoint EOF/error/TTL/close/Drop thu hồi host context và discard pending overlay; host handle clone không kéo dài quyền sau owner đóng.
- **Sửa `src/cli/commands/agent.rs`**:
  - Tái sử dụng supervisor/readiness/cleanup cho staged catalog.
  - Thêm OwnedProcessGroup Drop guard để signal group adapter/bridge khi future bị caller drop; đường await bình thường vẫn đóng MCP, reap leader rồi dọn scratch.
  - Không claim Drop thực hiện synchronous reap, subreaper/cgroup hoặc kill descendant đã tự setsid.
- **Sửa `src/modules/mcp/mod.rs`**, export host edit module; **mở rộng `tests/agent_mcp.rs`** với production-bound staged/approval/discard/lifecycle tests.

Tất cả code mới/sửa có bilingual module/function documentation. Source/test/report mutation qua MCP EditWorkspace/FileService; không dùng direct filesystem write để nghiệm thu commit.

### Profile và gate vận hành

`BoundMcpSession::create` tiếp tục là reader. Staged library API chỉ dành cho host đã xác thực project/operator và chọn adapter profile cô lập; nó không tự chứng minh OS isolation/discovery. Host approval service trong memory đã được triển khai, không dùng boolean/test-flag production để bỏ gate.

Public `forgerust agent run` vẫn fail-closed, chưa có CLI switch hoặc HTTP route mở staged live. Thiếu upstream discovery/auth/runner evidence thì không dùng library prerequisite như bằng chứng profile live đã được duyệt. UI pause/approve của ứng dụng thật chưa được tích hợp; local test gọi host API rõ ràng để nghiệm thu service, không gọi ACP permission là approval.

Policy cleanup: **discard**, không host-retain pending. Approval/host review không serialize vào session declaration. Commit đã được host chấp thuận và nhận xử lý có production transaction/journal riêng; không claim việc drop future commit là rollback durable transaction đã bắt đầu.

### Nghiệm thu local theo boundary

| Boundary | Evidence mới |
| --- | --- |
| Staging | write_file/edit_file/delete_file/apply_patch qua MCP và EditWorkspace; file thật giữ bytes ban đầu, created file chưa xuất hiện, deleted file vẫn trên disk trước commit |
| Overlay inspection | file_read thấy staged bytes; edit_status/edit_diff đúng workspace; session/project B không thấy diff A |
| Scope/path | Project/workspace giả, traversal, absolute path, .git target bị deny; code giữ FileService boundary |
| Read-only regression | Bốn reader, policy catalog, cross-project credentials và negative endpoint tests cũ chạy lại |
| Host approval | Agent edit_commit thiếu approval hoặc truyền approval=true đều bị deny; host review/approve/commit riêng mới thay file thật |
| Approval integrity | Changed diff trước approve, changed generation sau approve, expiry, cross-session/project và superseded/consumed nonce bị reject |
| Conflict | Thay base disk qua FileService với expected checksum rồi host commit bị reject, không ghi đè thay đổi ngoài |
| Durable commit | Host commit trả state=committed và receipt production; FileService đọc lại đúng file sửa/tạo/xóa; project B giữ nguyên |
| Discard/Drop | Host discard và Bound owner Drop thu hồi grant/pending overlay mà không đổi source |
| ACP lifecycle | Fake ACP mở bridge MCP thật, stage bytes; completion/error/ACP EOF/MCP EOF/protocol error/timeout/cancel/readiness failure/spawn failure không commit implicit |
| Future cancellation | Đợi staged text xuất hiện rồi drop supervisor future; host review không còn khả dụng, endpoint đóng và file thật giữ nguyên |
| Quotas/race | Unit production helper cho quota matrix và stale expected generation bị chặn trước I/O/state transition |

Một approval là capability consume-by-value, không có API clone/deserialize/replay. Test thêm hai approval cùng snapshot để chứng minh superseded/consumed slot bị deny; không claim UI human approval E2E từ API test.

### Validation source cuối

| Gate | Kết quả source cuối |
| --- | --- |
| cargo fmt/check/diff | Exit 0 |
| cargo test --lib agent | **9 passed / 0 failed / 0 ignored** |
| cargo test --test agent_acp | **1 passed / 0 failed / 0 ignored** |
| cargo test --test agent_mcp | **7 passed / 0 failed / 0 ignored** |
| cargo test --all-targets | **406 passed / 0 failed / 1 ignored**, 89 summaries |
| Disposable schema cleanup | PASS; chỉ schema UUID do harness tạo được drop |

Ignored: migration_up_down_and_atomic_retry cần R6_ISOLATED_DATABASE_URL; không tính PASS. Logs: .forgerust/tmp/acp-r8-final-*.log.

Các lần targeted trung gian có 4/2 và 5/2 (passed/failed); full chưa chạy. Có lỗi fixture newline, thiếu expected checksum và kỳ vọng source=edit_overlay trong khi production file_read trả source=staged. Sau khi sửa fixture, hai ca adapter vẫn fail; diagnostic cô lập xác định **lỗi production**: nhánh edit_begin idempotent trả metadata trực tiếp thay vì MCP tool result content/structuredContent. Đã sửa contract response, bỏ diagnostic tạm và chạy lại toàn bộ validation trên source cuối. Không coi các lần fail là PASS. Các unit quota/atomic generation và future-drop tests thuộc source cuối.

### Source/checksum evidence

- `src/modules/mcp/agent_edits.rs`: `sha256:dc2b2c04f80f8ab46e691ac5ae2b85c363b5ae3b8d037cfcb927cc5a7f11a1ee`.
- `src/modules/mcp/agent_session.rs`: `sha256:24fc0bf3798e07757f29a2d68848f888237f4c1198b0f6eaa0e664c8af1fd214`.
- `src/modules/mcp/server.rs`: `sha256:83a2286b8f27f16eb38e266e17db6439fd62bbe656e58998281cd509dfedc94e`.
- `src/modules/tools/edit_overlay.rs`: `sha256:445b507988c202efdf6c4236d1a334300e10bec6dedc9f87da6d1e19ad13a3fb`.
- `src/cli/commands/agent.rs`: `sha256:0db421bdc4d6b370888b90a0d9f01717acd8b4516aab150537b1367c6c5eedba`.
- `src/modules/mcp/mod.rs`: `sha256:2e622b80de86839dacf18ea0dfd333607a4d364a9891fcdeecb74be03e691f0a`.
- `tests/agent_mcp.rs`: `sha256:49d775c192db35a8d122860396557dbaabf96444747f43417b792527cac9cd76`.

Navigation dùng code_search → code_read cho admission, profile, index/commit tests; method chưa được index được đọc từ đúng file bằng file_read và ghi nhận fallback, không claim code_read PASS cho method vắng index.

### Acceptance và giới hạn

- **PASS local staged-edit boundary:** overlay, approval, durable commit, conflict, expiry, discard, future-drop cleanup và no implicit commit.
- **NOT VERIFIED/BLOCKED:** Codex/Claude upstream contract/live, external-discovery isolation, OS sandbox/descendant cleanup, host UI approval và Remote CI.
- Phase 1 tiếp tục **PARTIAL**.

- **Upstream Codex contract riêng: NOT VERIFIED; Claude contract riêng: NOT VERIFIED**. Fixture offline lặp backend/builder không phải upstream compatibility evidence.
- **Live Codex/Claude, external-discovery và OS runner isolation: BLOCKED/NOT VERIFIED** như Revision 7. Không gửi prompt model, không copy credential store, không tự upgrade binary. Claude minimum prerequisite gần nhất vẫn chưa đạt; không đo lại version thành evidence mới trong Revision 8.
- **Host UI approval và authenticated live profile admission: chưa tích hợp**; service chỉ nhận explicit trusted-host API, không mở live CLI khi chưa có operational gates.
- **Dedicated symlink escape qua staged MCP: NOT VERIFIED mới**; FileService existing no-follow policy được giữ, traversal/absolute/.git có targeted evidence riêng.
- **Detached descendants/subreaper/cgroup, OS Ctrl-C live và synchronous reap sau caller-abort: NOT VERIFIED**; Drop guard chỉ signal owned group.
- **Remote CI: NOT RUN**; không commit/push hoặc cài CLI global trong lượt này.
- Phase 1 tiếp tục **PARTIAL** theo Revision 8. Không biến local staged/approval PASS thành full live acceptance.


## Revision 9 — Path/range streaming file_read qua ACP → MCP (2026-12-12)

Trạng thái: **PASS local cho contract bounded path/range đã kiểm thử; toàn Phase 1 vẫn PARTIAL**. Không mở public CLI live, không thay approval commit và không suy upstream compatibility từ fake ACP.

### Tóm tắt report trước khi bổ sung

Revision 1–6 đã có transport ACP v1, scratch FileService, cancel/supervision, project-bound endpoint/bridge và registry admission. Revision 7 củng cố read-only, readiness, limits và isolation; Revision 8 thêm session-owned staged overlay, host review/approval/commit, conflict/expiry/discard và future-drop cleanup. Evidence gần nhất Revision 8: 9 agent unit / 1 CLI / 7 MCP tests; một full run 406 passed / 0 failed / 1 ignored. Toàn Phase 1 là PARTIAL; contract fixtures Codex/Claude độc lập, live auth/discovery/runner isolation, host UI approval và Remote CI chưa đạt. Ignored migration test cần R6_ISOLATED_DATABASE_URL. Giữ toàn bộ lịch sử trên; kết quả dưới đây là các lượt chạy mới trên source Revision 9.

### Implementation và file chịu trách nhiệm

- `src/modules/files/search.rs`: tách `open_search_file` nội bộ từ reader hiện có, giữ regular-file/size/no-follow/root checks và kiểm tra identity handle. Đường legacy vẫn dùng helper đó; file_read lấy reader qua FileService.
- `src/modules/files/service.rs`: thêm `inspect_source_snapshot` crate-private. Acquire read guard, resolve scope project-relative, fingerprint trước, mở bounded no-follow reader trong spawn_blocking, giữ guard qua lần kiểm tra fingerprint sau. Source đổi trả WorkspaceBusy; callback/handle không xuất hiện trong MCP arguments. Thêm test mutation deterministic: helper atomic_write của FileService thay file sau khi reader đã mở; post-read guard từ chối result. Đây là mô phỏng external replacement qua helper confined, không bỏ guard trong production public API.
- `src/modules/tools/file_read.rs`: disk và immutable staged snapshot dùng chung scanner 8192 byte. Hash SHA-256 incremental và total_lines đi qua toàn snapshot; chỉ giữ excerpt bounded cùng carry UTF-8 tối đa vài byte. Không còn clone toàn overlay, đọc toàn disk thành Vec hoặc tạo vector tất cả các dòng để chọn range. split_inclusive chỉ duyệt từng chunk/excerpt bằng iterator.
- Sửa continuation: next_byte_offset là offset tuyệt đối trong snapshot, kể cả range ở xa đầu file, dòng dài qua nhiều chunk, Unicode bị giới hạn byte và khi kết thúc range trước EOF. bytes_returned bằng content.len(); numbered_content giữ riêng. Khi không trả được byte nào, start_line/end_line là 0.
- `src/modules/mcp/agent_session.rs`: readiness kiểm tra schema file_read có đủ path/start_line/end_line/max_bytes/include_line_numbers, required path và additionalProperties=false với bounds đã định nghĩa. Schema thiếu field hoặc nới byte limit bị từ chối trước prompt; giữ đúng catalog từ registry snapshot.
- `tests/file_read.rs`: mở rộng disk/overlay/path/limit acceptance, range gần dòng 50.000, checksum disk, file quá 2 MiB dù max_bytes=65536, missing file, staged pagination và real stdio range forwarding.
- `tests/agent_mcp.rs`: literal ACP fixture gọi production MCP bridge với range giữa file, byte cap, numbered output, checksum và continuation; chạy cả read-only và staged lifecycle. Project/workspace/root/transaction overrides vẫn bị deny. Fixture này là plumbing offline, không phải adapter Codex/Claude thật.

Không thêm tool. Dispatcher production hiện có deserialize nguyên FileReadRequest vào shared file_read; không chuyển path thành symbol lookup. Hai profile forgerust_read_only/forgerust_staged_edit tiếp tục dùng trusted Session; direct_text_only giữ MCP rỗng và không có project binding. Không thay host approval hoặc mở edit_commit cho agent.

### Contract đầu ra và giới hạn

- Default start_line=1, end_line=start+79, max_bytes=65536; tối đa 500 dòng/request và 2 MiB/snapshot. max_bytes không nâng giới hạn snapshot.
- LF/CRLF được giữ nguyên trong content; dòng cuối không newline vẫn được đếm. Invalid UTF-8/NUL ở bất kỳ vị trí nào bị reject, kể cả sau excerpt đã đủ byte.
- SHA-256 là checksum toàn snapshot hợp lệ. include_line_numbers chỉ tạo numbered_content; không thay raw content/checksum/offset.
- File rỗng trả content rỗng, range 0/0, total_lines=0 và không continuation. Start vượt EOF của file không rỗng trả invalid_range. Byte limit nhỏ hơn ký tự UTF-8 đầu tiên trả excerpt rỗng với range 0/0 và continuation tại offset ký tự chưa trả.
- Deleted staged entry trả file_not_found; Modified/Created đọc overlay cùng scanner, không commit và không đọc lại bytes disk cũ.
- Snapshot mutation test chứng minh external atomic replacement bị từ chối. Không nâng fingerprint metadata hiện có thành cam kết chống mọi external writer có khả năng phục hồi metadata hoặc thành OS snapshot/sandbox.

### Evidence theo boundary

| Boundary | Evidence mới / regression source cuối |
| --- | --- |
| Direct path/range streaming | 3 unit tests: LF/CRLF và Unicode qua các vị trí quanh 8192; dòng dài nhiều chunk; range đầu/giữa/cuối; empty/EOF; limit giữa dòng/ký tự; invalid UTF-8/NUL sau nhiều chunk; checksum toàn snapshot và absolute offset |
| FileService disk snapshot | 1 unit mutation test + disk integration: requested range gần dòng 50.000, size policy và checksum khớp FileService |
| Staged overlay reads | Modified/Created/Deleted và bounded pagination qua cùng scanner; snapshot/session ownership giữ nguyên |
| ACP → MCP forwarding | Fake ACP → Cargo binary agent-mcp-bridge → production registry/dispatcher/FileService thật; start=2/end=2 trả chính xác second CRLF, next_line=3 và next_byte_offset=14; max_bytes=4 trả đúng partial excerpt/numbering |
| Project/session/path isolation | Traversal, absolute/protected/missing paths và caller scope overrides bị deny; credential/project A/B regression được chạy lại |
| Mutation detection | Atomic replacement trong callback snapshot trả WorkspaceBusy sau read; không publish result |
| No index side effect | file_read trên fixture chưa index giữ COUNT(code_index_files)=0 cho project; production path không gọi code_read/code_search |
| Read-only regression | Catalog bốn reader, admission, readiness, endpoint auth/TTL/limits/lifecycle trong 7 MCP integration tests chạy lại |
| Approval/no implicit commit | Host review/approval/expiry/conflict/discard/future-drop và completion/error/EOF/timeout/cancel cleanup chạy lại trong cùng suite MCP |

Các hàng dùng chung integration suite; không cộng số tests giữa các hàng thành aggregate giả. Dedicated symlink-escape qua staged MCP của backlog Phase 1 chưa được đóng bằng test mới; no-follow/root policy được giữ nguyên.

### Validation source cuối

| Lệnh | Kết quả mới |
| --- | --- |
| cargo fmt --all --check | Exit 0 |
| CARGO_INCREMENTAL=0 cargo check --all-targets | Exit 0; warnings hiện hữu |
| git diff --check | Exit 0 |
| CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1 | **9 passed / 0 failed / 0 ignored** |
| CARGO_INCREMENTAL=0 cargo test --lib file_read -- --test-threads=1 | **4 passed / 0 failed / 0 ignored**: 3 streaming + 1 FileService mutation |
| CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1 | **1 passed / 0 failed / 0 ignored** |
| CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1 | **7 passed / 0 failed / 0 ignored** |
| CARGO_INCREMENTAL=0 cargo test --test file_read -- --test-threads=1 | **2 passed / 0 failed / 0 ignored** |
| CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1 | Exit 0; **408 passed / 0 failed / 1 ignored**, **89 summaries** trong một full run |
| Disposable cleanup | PASS; outer schema UUID từng lượt và schema con do fixtures sở hữu được dọn đúng tên |

Full aggregate không cộng targeted counts. Ignored: `migration_up_down_and_atomic_retry`, cần `R6_ISOLATED_DATABASE_URL` trỏ fresh disposable database; không tính là PASS.

Logs fmt/check/diff: `.forgerust/tmp/acp-r9-final-{fmt,check,diff}.log`. Test logs: `.forgerust/tmp/r8-acp-r9-final-{agent-unit,streaming,agent-cli,agent-mcp,file-read,full}.log`; prefix r8 là tên harness tái sử dụng, nội dung là run Revision 9 mới. Harness chỉ override env validation và CREATE/DROP schema UUID sở hữu; không xóa theo prefix, không sửa database nghiệp vụ hoặc settings global. Có build-lock waits do môi trường còn Cargo khác; các test gates của lượt này được chạy tuần tự.

Lượt trung gian có 1/1 streaming test khi sửa offset và 1/1 file_read integration khi kỳ vọng fixture còn nội dung cũ; một cargo check bắt lỗi tên helper/field fixture. Đã sửa rồi chạy lại toàn bộ gates source cuối ở bảng trên. Không coi lỗi trung gian là PASS.

### Source evidence và workflow

Đầu lượt có fallback rg/direct inspection và patch trực tiếp trước khi discover đúng MCP tools; không ghi phần đó thành MCP evidence. Sau discovery, đã dùng code_search → code_read, file_read và checksum-guarded EditWorkspace/FileService cho các chỉnh sửa tiếp theo và hậu kiểm. Kết quả code_read cho excerpt, verify_profile_catalog, fake_adapter và snapshot mutation test có checksum khớp index source cuối. Không có claim tool unavailable sau khi tools đã được discover.

- `src/modules/tools/file_read.rs`: `sha256:ab68c574d5554335258e4cde862fc49c0125087052b7168b1bd504d092ebae81`.
- `src/modules/files/service.rs`: `sha256:29743bb0be3f3f80c85143bec104fd03b1cc21ee4963fd2c7bd71275860c5023`.
- `src/modules/files/search.rs`: `sha256:2acb613ded5224dd9c8f50b81a9e2b419de25330ddadfc66b545574f01166dfc`.
- `src/modules/mcp/agent_session.rs`: `sha256:484be6c7e61240d283705e10a2a5518bf44a547fcae417f02ac702b585fae035`.
- `tests/file_read.rs`: `sha256:6717ae895ec5bf07ea4863c478f892ed82575172dd67108866ac793aa18e0c85`.
- `tests/agent_mcp.rs`: `sha256:27f9e0ad4f961e9ff4f338ac308cba8d8ebfc63efb4c9c2b38a8d9e4f9cfc4bc`.

### Acceptance và phần còn thiếu

- **Revision 9 local bounded path/range contract: PASS trong phạm vi matrix và full regression mới ở trên.**
- **Toàn Phase 1: PARTIAL**. Public agent run tiếp tục fail-closed; library host-bound profiles không tự trở thành live admission.
- Codex upstream contract fixture độc lập: **NOT VERIFIED**; Codex live completion/tool-read/cancel: **NOT VERIFIED/BLOCKED** bởi operational auth/discovery/runner gates. Không chạy lại version probe hoặc gửi model prompt trong Revision 9.
- Claude upstream contract fixture độc lập: **NOT VERIFIED**; Claude live: **NOT VERIFIED/BLOCKED**. Minimum-version prerequisite chưa được xác minh lại; không dùng thông tin version cũ như evidence mới.
- External/user/project MCP discovery isolation: **NOT VERIFIED**. Validator một declaration host không chứng minh adapter upstream không discovery.
- Host UI approval/live profile admission, dedicated staged symlink attack, OS sandbox/marker denial, detached descendants/subreaper/cgroup và Ctrl-C OS live: **NOT VERIFIED trong Revision 9**; giữ backlog đã ghi ở Revision 8.
- Remote CI: **NOT RUN**; không có exact remote SHA/run. Không commit/push hoặc cài lại CLI global trong lượt này.


## Operational preflight — gateway và adapter Codex thật (2026-12-12)

### Tóm tắt trước khi bổ sung

Revision 9 ghi local file_read PASS, full 408 passed / 0 failed / 1 ignored, toàn Phase 1 PARTIAL. Gate Codex/Claude live, external discovery, OS runner và exact-SHA Remote CI chưa đạt. Bổ sung dưới đây là probe thực tế mới, không phải implementation/acceptance đầy đủ Revision 10; không thay số liệu full regression trước đó.

### Kết quả terminal thực tế

- Operator xác nhận dùng gateway/API hiện có và yêu cầu tự kiểm tra trên terminal. Không yêu cầu đăng nhập lại.
- Codex CLI global: **0.175.0**. Login status nhận diện API key đã cấu hình; status này riêng nó không chứng minh network authentication.
- Đọc chọn lọc provider/model từ config hiện có, giữ secret trong process memory; authenticated GET models tới đúng gateway cấu hình trả **HTTP 200**, có model đang cấu hình. Không ghi key/header/provider URL vào report. Đây là gateway discovery/auth evidence, chưa phải model completion.
- Adapter local đã có: **@agentclientprotocol/codex-acp 2.13.0**. Package dependency Codex: **0.172.0**; không nhầm với CLI global 0.175.0. Không tải/cài/nâng binary.
- Chạy upstream adapter thật trong bubblewrap: **initialize ACP protocol 1 PASS**, response agentInfo đúng tên adapter/version. Không dùng literal fake adapter cho probe này.
- Mount allowlist chỉ có runtime hệ thống/Node và package adapter read-only; home và workspace là thư mục namespace mới, không mount home thật hoặc source project. Không cấp provider key cho adapter trong handshake probe; network namespace đóng.
- Probe OS riêng trả **6/6 true**: host home hidden, project root hidden, host etc hidden, scratch write allowed, system read-only, network denied. Đây là evidence đúng cấu hình probe, chưa phải AgentRunner production hoặc gateway-only egress.
- Adapter probe được kill/reap bounded sau initialize. Không claim cancel acknowledgement, streaming, detached-descendant cleanup hoặc prompt completion.
- Hai lần mount ban đầu chưa đúng runtime Node/package resolution nên initialize fail; đã sửa mount allowlist và CODEX_PATH trỏ native executable của package, rồi handshake thật thành công. Không sửa/cài lại package hoặc coi lần lỗi là PASS.

### Blocker xác định từ source

Source from_environment trong src/cli/commands/agent.rs luôn tạo DirectProfile với available=false, kể cả khi isolation/auth marker là verified. Đây là thiếu implementation runner, **không phải lỗi tài khoản của operator**.

Chưa có production boundary cấp gateway credential có kiểm soát và gateway-only egress trong OS sandbox; network namespace probe hiện chặn mọi kết nối, gồm gateway và endpoint MCP host. Cần triển khai broker/runner transport được giới hạn cho gateway và bound MCP, rồi nối vào supervisor và chạy prompt/tool/cancel thật. Không mở network host hoặc bỏ profile guard chỉ để tạo kết quả live PASS.

### Remote và acceptance

GitHub CLI đã xác thực được account operator. Đã đọc danh sách runs: các runs gần nhất thuộc SHA 271f1598c58f64b8221877853f5277c8d761fcfb; Search Validation failed, Edit Workspace Gate succeeded. Không dùng các runs đó làm evidence ACP source hiện tại. HEAD kiểm tra là 6bc09ea32fdb4bd8c41a29ddd31a83b59670f200, working tree còn source ACP chưa commit.

Không commit/push/dispatch trong lượt probe. Không cần operator cung cấp lại credential cho các preflight đã chạy. Codex model prompt → ForgeRust MCP → file_read, streaming/cancel live và gateway egress isolation vẫn **NOT VERIFIED**; Claude không được probe trong lượt này. Phase 1 tiếp tục **PARTIAL**. Chỉ cập nhật tài liệu, không chạy lại cargo/full regression vì không đổi source.

## Revision 10 — Linux runner, gateway/MCP broker và Codex live (2026-12-12)

Trạng thái: **PARTIAL toàn Revision 10/Phase 1**. Runner Codex, local namespace/broker matrix, Codex live và full regression mới đã PASS trong phạm vi dưới đây. Claude chưa đạt prerequisite version; Remote CI exact source SHA chưa chạy. Không gọi workflow mới chưa push là Remote CI PASS.

### Tóm tắt report trước khi bổ sung

Revision 1–8 đã có ACP transport/supervision, FileService scratch, registry/project-bound MCP bridge, read-only isolation và session-owned staged edits với host approval. Revision 9 thay file_read sang bounded streaming path/range, local PASS; full mới nhất khi đó 408 passed / 0 failed / 1 ignored. Operational preflight bổ sung gateway models HTTP 200, Codex ACP 2.13.0 initialize trong bubblewrap và 6 probe filesystem/network đạt; chưa có production runner, prompt/tool/cancel hoặc remote CI. DirectProfile khi đó luôn unavailable. Những kết quả này giữ nguyên là lịch sử, không được dùng thay validation source Revision 10.

### Runner/profile implementation

**Thêm src/cli/commands/agent_runner.rs**:

- AgentRunner do trusted embedding host tạo, sở hữu broker Child, Unix socket trong FileService AgentWorkspace private và capability evidence có created/expires tối đa 600 giây. Metadata evidence chỉ chứa backend/version/policy labels và Instant, không có key hoặc secret path.
- Không cấp available từ environment marker. Kiểm tra Linux, budget, HTTPS origin không userinfo/query/fragment, gateway base path được hỗ trợ, key/model bounds, MCP loopback IPv4 do host chọn và pinned runtime versions trước spawn.
- Codex ACP **2.13.0**, native package Codex **0.172.0** được kiểm tra riêng bằng output version giới hạn 256 byte/deadline. Global Codex **0.175.0** không được dùng nhầm làm package-version evidence.
- Bubblewrap --unshare-all/--new-session/--die-with-parent giữ filesystem/PID/network namespace riêng. Chỉ mount read-only system/runtime/Node/bridge binary được host chọn và một Unix socket; không mount project root/home/global settings/credential store.
- Root runtime Node chỉ được /usr hoặc directory ngay dưới /opt; không cho chọn mount root/home qua cấu hình runtime.
- Namespace /work, /tmp, /home/agent và CODEX_HOME là filesystem tạm; launcher chỉ mở namespace loopback, không mở host network.
- close() kill/reap broker bounded rồi dọn đúng directory FileService thuộc run; Drop thu hồi broker khi caller-abort nhưng không claim synchronous reap từ Drop.

**Thêm agent_broker.py**, embed vào runner bằng include_str:

- Host broker nhận gateway/key/MCP route qua stdin private, không qua argv/prompt/file repo hoặc environment adapter.
- Một Unix listener riêng, tối đa 4 connections/worker, lifetime tối đa 600 giây. HTTP header <=32 KiB, request body <=2 MiB, response/MCP traffic <=16 MiB, socket/upstream timeouts bounded.
- Chỉ GET /v1/models và POST /v1/responses, không query/absolute URI/CONNECT, không duplicate headers, Transfer-Encoding/Expect hoặc Content-Length sai/quá giới hạn.
- Upstream chỉ HTTPS origin từ trusted host profile, certificate validation mặc định; broker tự thay Authorization, không forward caller headers và không follow redirect. Chỉ gửi response 200 có JSON/SSE content type, lỗi trả mã generic.
- MCP relay chỉ tới port loopback của host-bound endpoint đã chọn, không nhận destination từ request; token MCP vẫn do session bridge xác thực. Không cấp provider credential cho MCP bridge.
- Không log request/response body, Authorization, URL provider, raw stderr hoặc transcript.

**Thêm agent_namespace.py**, embed vào runner:

- Chuyển namespace-local fixed gateway port và đúng MCP port sang Unix broker; bounded concurrency 4 mỗi relay, fixed-size chunks/timeouts.
- Dựng CODEX_CONFIG mới từ host model và internal gateway; không copy toàn bộ user config. Home/settings project thật không nằm trong mount tree.
- Pin CODEX_PATH native package; read-only mode, approval never, shell/multi-agent flags disabled. OS boundary vẫn là namespace/broker, không lấy config flag làm chứng minh OS isolation.

**Sửa src/modules/files/agent_workspace.rs**:

- Thêm bootstrap FileService helpers kiểm tra runtime/executable và đọc bounded <=64 KiB một Codex profile operator chọn.
- Chỉ trích provider/model/key cần thiết ở host; không mount/copy auth store vào adapter. Profile path là host configuration, không là prompt/MCP argument.

**Sửa src/cli/commands/agent.rs và mod.rs**:

- supervised_isolated nhận AgentRunner thật và optional BoundMcpSession, vẫn gọi shared supervised_config → session/setup/prompt_updates/cleanup. Không thêm transport ACP thứ hai.
- Namespace cwd trong session/new là /work. MCP declaration vẫn do bound session sinh/validate, đúng một ForgeRust server; isolated command chỉ mount bridge binary.
- Upstream mở MCP bất đồng bộ: chờ readiness tối đa 10 giây, vẫn fail trước prompt nếu catalog/session không verified; endpoint đóng trả mcp_unavailable, không fallback MCP rỗng.
- Khi upstream hỏi MCP permission, chỉ allow_once reader forgerust đã có tool_call announcement đúng session/call ID, tối đa 64 pending IDs; consume ID một lần. Không nhận shell/client filesystem, tool ghi hoặc edit_commit. Permission ACP không phải host approval commit.
- Cancel vẫn qua notification session/cancel và grace period production; thêm log metadata fixed về cancel_requested/adapter_cancel_acknowledged, không log frame thô.
- Public Codex CLI chỉ mở khi operator cấu hình rõ pinned runtime/node/profile và adapter khớp runtime; profile.from_runner kiểm tra actual capability trước chạy. Marker verified riêng lẻ tiếp tục fail closed. Public command hiện là direct text profile; ForgeRust-bound run được nghiệm thu qua trusted library host API, không thêm flag project/staged CLI.

### Codex upstream/live evidence source cuối

**Thêm tests/agent_runner_live.rs**, ignored mặc định để không tự phát sinh phí trong CI; lượt này chạy riêng có opt-in rõ và gateway/API đã được operator cho phép trong hội thoại.

| Gate | Kết quả live mới |
| --- | --- |
| Adapter/package | Upstream Codex ACP 2.13.0 + native package Codex 0.172.0 |
| Runner/profile | AgentRunner Linux namespace; forgerust_read_only cho completion/read, direct cho cancel |
| Auth/network | Gateway/key từ operator-selected profile qua FileService host bootstrap; credential giữ ở broker; adapter gọi namespace loopback |
| ACP initialize/session/new | PASS qua transport production; initialize protocol 1, session tạo thành công |
| MCP readiness | PASS trước prompt; declaration do BoundMcpSession cấp, bridge Cargo binary và registry/FileService thật |
| Live file_read | PASS: model gọi path sample.md dòng 2; kết quả chứa marker UUID chỉ có trong file fixture, không có trong prompt |
| Streaming/completion | PASS: **136 text delta writes**, result end_turn; không in model transcript |
| Cancel | PASS: hủy lượt riêng sau delta đầu; log **cancel_requested=true, adapter_cancel_acknowledged=true**, result cancelled |
| Cleanup | Supervisor cleanup được await; log **broker_closed=true, scratch_cleaned=true** ở cả hai lượt; fixture root/schema disposable được dọn |
| Test result | **1 passed / 0 failed / 0 ignored**, 23,27 giây ở explicit live run |

Completion success đòi end_turn qua production supervisor, không suy từ models HTTP 200. UUID excerpt được dùng làm bằng chứng tool read; text nằm trong RAM test, không ghi transcript vào report/log. Cancel response riêng được kiểm tra stopReason=cancelled, không gọi signal kill là adapter acknowledgement.

Đã chạy thêm **CLI thật** target/debug/forgerust agent run với profile/runtime operator-selected và prompt vô hại: **exit 0, expected_reply=true, output_bytes=13, stderr rỗng**. Không log raw output/provider/key. Đây là smoke public direct admission, không claim public CLI đã có project-bound/staged options. Không cài lại binary global.

### Claude contract/live — giữ độc lập

- Chạy claude --version thật trong lượt này: **2.1.314**.
- Minimum adapter reference **2.1.328** chưa đạt; giữ **unsupported_version/BLOCKED trước live spawn**. Không tự upgrade global binary hoặc bỏ guard.
- Không chạy Claude model prompt; không suy compatibility, settingSources/discovery hoặc cancel từ Codex.
- Claude runner/profile riêng và upstream contract/live vẫn **NOT VERIFIED/BLOCKED**; đây là acceptance gap của chính Phase 1.

### Filesystem, network/credential và process evidence

| Boundary | Local production-path evidence |
| --- | --- |
| Filesystem | Thực thi namespace_base thật; home/project/host etc không hiện; scratch ghi được; system read-only; symlink tới host auth không resolve |
| Network | Namespace không connect ra internet trực tiếp; live request chỉ ra qua mounted broker; không mở host network |
| Broker admission | Production parser reject CONNECT/proxy absolute URI/query, duplicate/framing headers, oversized body/header, negative length và GET body |
| Origin/credential/redirect | Production gateway function với fake upstream transport: origin/path/method pinned, caller Authorization bị thay bằng host credential, secret không nằm trong output, SSE chunks giữ nguyên, upstream 302 trả 502 và không connect target mới |
| Profile | HTTPS origin, userinfo/query/path và missing auth bị reject trước runtime/broker spawn |
| Permission | Forged/cross-session/non-MCP option, unknown tool-call ID và replay bị reject; không mở approval mutation |
| Detached child | Namespace test sinh descendant tự setsid và giữ stdout; bwrap init kết thúc, descendant không giữ process/output sống quá deadline 10 giây |
| Lifecycle regression | 7 MCP integration tests completion/error/EOF/timeout/cancel/Drop, approval/discard và project isolation chạy lại |

Detached test là evidence cho descendant fixture đã tạo trong PID namespace, không claim đã enumerate/reap mọi descendant adapter live hoặc có cgroup/subreaper host-wide. Live leader/runner/broker cleanup có awaited evidence riêng; OS Ctrl-C qua terminal tương tác chưa chạy, cancel live dùng future sau delta.

Filesystem namespace làm host user/project settings không thể đọc theo mount policy. **MCP bẫy riêng trong config user/project và đầy đủ hooks/plugins/discovery matrix chưa có test upstream riêng**, nên external discovery acceptance tổng thể giữ PARTIAL/NOT VERIFIED; không biến marker hidden thành claim toàn bộ adapter-discovery contract.

### Local validation source cuối

| Gate | Kết quả mới |
| --- | --- |
| cargo fmt --all --check | Exit 0 |
| CARGO_INCREMENTAL=0 cargo check --all-targets | Exit 0; warnings hiện hữu |
| git diff --check | Exit 0 |
| cargo test --lib agent -- --test-threads=1 | **14 passed / 0 failed / 0 ignored** |
| cargo test --test agent_acp -- --test-threads=1 | **1 passed / 0 failed / 0 ignored** |
| cargo test --test agent_mcp -- --test-threads=1 | **7 passed / 0 failed / 0 ignored**; final-mcp và final-mcp2 là hai run riêng, không cộng |
| cargo test --test file_read -- --test-threads=1 | **2 passed / 0 failed / 0 ignored** |
| cargo test --test agent_runner_live -- --ignored --nocapture --test-threads=1 | **1 passed / 0 failed / 0 ignored**, explicit opt-in live source cuối |
| cargo test --all-targets --no-fail-fast -- --test-threads=1 | Exit 0; **413 passed / 0 failed / 2 ignored**, **90 summaries** trong một full run mới |
| Python helpers | AST parse PASS cho cả hai helper; production broker tests chạy Python thật |
| Disposable cleanup | PASS; chỉ schema UUID do harness/fixture sở hữu và fixture roots được dọn |

Các Cargo test/check đều dùng CARGO_INCREMENTAL=0. Full aggregate không cộng targeted hoặc explicit live count. Hai ignored trong full:
1. codex_upstream_live_completion_mcp_and_cancel: có explicit live PASS riêng ở trên, full không tự chạy model có phí.
2. migration_up_down_and_atomic_retry: cần R6_ISOLATED_DATABASE_URL trỏ database fresh riêng; **chưa chạy**, không tính PASS.

Logs: .forgerust/tmp/acp-r10-final-{fmt,check,diff}.log; .forgerust/tmp/r8-acp-r10-final-{unit,cli,mcp,mcp2,live,file-read,full}.log. Prefix r8 là harness tái sử dụng, nội dung các file này là run Revision 10 mới. Có build-lock waits do Cargo khác trong môi trường; không dùng số liệu các revision trước để bù validation.

### Failures trung gian và correction

- Live lần đầu và live2: MCP readiness chưa verified trước prompt; completion/read fail, cancel live đã có delta. Đã sửa mount bridge theo đúng declaration path và thêm bounded readiness wait, không bypass guard.
- Live3: nhận **22 delta** rồi bị từ chối client capability khi upstream hỏi MCP reader permission; tool read/completion fail. Đối chiếu upstream permission metadata/correlated tool-call contract, thêm reader-only single-use approval và negative test.
- Live4: completion/read/cancel PASS với 78 delta, nhưng chưa phải source cuối; dùng final-live 136 delta ở bảng acceptance.
- Một check trung gian fail do tên Value bị tracing macro shadow; sửa thành variable boolean ngoài macro rồi chạy lại check/targeted/live/full.
- Một edit_file bị base_changed sau format: đọc lại bằng file_read/checksum rồi sửa; không force ghi đè base.
- Không gọi các lần lỗi hoặc run trung gian là acceptance PASS source cuối.

### Remote CI exact SHA

**Thêm .github/workflows/agent-acp.yml**: Ubuntu 24.04, MariaDB service disposable, bubblewrap/Python/client prerequisites, checkout SHA assertion, fmt/check/diff, serial agent/MCP/file_read và full all-targets. Không cấp provider credential; live test tiếp tục ignored. Namespace test fail nếu OS boundary không hoạt động, không silently skip. Điều chỉnh unprivileged-userns chỉ trên CI VM, không sửa kernel policy máy operator.

- Workflow **đã viết nhưng chưa push/chạy**: **Remote CI NOT RUN**.
- HEAD hiện có: **6bc09ea32fdb4bd8c41a29ddd31a83b59670f200**, branch ci/phase3-search-validation; source ACP hiện nằm trong working tree, chưa có exact source commit SHA/run ID.
- GitHub auth hoạt động từ preflight không thay quyền commit/push source của lượt này. Revision 10 §11 yêu cầu commit/push chỉ khi operator cho phép; lượt này chưa commit/push. Sau xác nhận cần commit source ACP đã review, push rồi chờ required jobs trên đúng SHA trước khi đổi trạng thái.
- Không dùng runs cũ 271f1598... hoặc local full PASS thành remote evidence.

### Source/checksum và workflow evidence

- `src/cli/commands/agent.rs`: `sha256:5fdb198ed1d1a1b3369f4fd052c864a78038935968391ff3e79da09569de356e`.
- `src/cli/commands/agent_runner.rs`: `sha256:ea9c31e436f5c7ebf47303d23606179761e15a7c30af4444808109ee96695fbb`.
- `src/cli/commands/agent_broker.py`: `sha256:d02cd84de805d56a5a020f60d2d26dc386f99d79fb0c73224df68383fbecb0ba`.
- `src/cli/commands/agent_namespace.py`: `sha256:6fe7186690558295c838520cfda3bd816114ffb333c42c428cc0cff41183f9de`.
- `src/modules/files/agent_workspace.rs`: `sha256:d808a2f0bafb97c053ee14c4c7b4925f6715b50d8e2c111c7154f52f319ede5c`.
- `tests/agent_runner_live.rs`: `sha256:14b5f9d90a3bb8de9acc5846cdd0ddae86344a73408e5a0cc731e4d6c5cdf1c4`.
- `.github/workflows/agent-acp.yml`: `sha256:a500059c38cea7f16ed323edcee78a7b03cc285f466a841632f75ee957aacdce`.

Code navigation/hậu kiểm dùng code_search → code_read cho supervised_bound/supervised_isolated, execute, cleanup_child, approve_bound_reader và hai test runner/live mới. Method prepare_codex chưa được index (symbol_not_found), dùng đúng file_read path/range/checksum để inspection; không claim method đó có indexed-read evidence. Source/helper/workflow mutation qua MCP EditWorkspace/FileService; format qua cargo fmt. Không stage runtime artifacts, secret hoặc transcript.

### Acceptance còn lại

- **Codex runner/broker + live completion/stream/file_read/cancel: PASS trong phạm vi host API/profile/runtime và fixture đã nghiệm thu.**
- **Local namespace/broker/permission tests và full regression mới: PASS**; không đồng nhất với security assurance cho mọi runtime/OS.
- **Claude: BLOCKED/unsupported prerequisite**, thiếu upstream contract/live riêng.
- **External discovery trap/hooks/plugins full matrix, host UI approval, OS Ctrl-C và exhaustive live descendant accounting: NOT VERIFIED**.
- **Remote CI exact source SHA: NOT RUN**, workflow đã chuẩn bị, cần authorization commit/push rồi run thực tế.
- **Revision 10 và toàn Phase 1 vẫn PARTIAL**, đúng Definition of Done; không chuyển các gate còn thiếu sang Phase 2.

## Revision 10 — Commit/push và nghiệm thu Remote CI (2026-12-12)

### Tóm tắt report trước khi bổ sung

Revision 10 đã có Linux namespace runner, gateway/MCP broker, Codex live completion/file_read/stream/cancel và public CLI smoke PASS. Local full regression là 413 passed / 0 failed / 2 ignored; Phase 1 PARTIAL do Claude version 2.1.314 chưa đạt minimum, discovery/hooks/plugins full matrix và Remote CI chưa đạt. Lượt cập nhật này chỉ đóng gate remote cho exact source SHA được ghi dưới đây; không chạy lại/claim mới cho live hoặc các backlog còn thiếu.

### Source đã commit và push

Operator đã xác nhận đồng ý commit/push và chạy CI.

- Source ACP: `efa84a196392e6fc2c4393ebe54c7e94fda61e66` — feat(agent): add isolated ACP runner and live MCP acceptance.
- CI correction: `07cb04276cd5d7a075012bbf2f44765addbefea8` — ci: install regression prerequisites and serialize database tests.
- Branch: `ci/phase3-search-validation`, remote GitHub `tienlavan77/rustforge`.
- Commit source gồm code/test/workflow và docs revision/report liên quan; không stage `.forgerust/edit-transactions/`, tmp/runtime, credentials hoặc model transcript.

### Lần fail đầu và sửa CI

Ở SHA efa84a1:

- ACP isolated runner run [48916526554](https://github.com/tienlavan77/rustforge/actions/runs/48916526554): **SUCCESS**, gồm targeted và full serial regression.
- Phase 4 run [48916526458](https://github.com/tienlavan77/rustforge/actions/runs/48916526458): **SUCCESS**.
- Phase 3 run [48916526382](https://github.com/tienlavan77/rustforge/actions/runs/48916526382): **FAILED**. Recovery test thiếu executable mariadb-dump trên runner; skill_search gặp MariaDB deadlock khi full suite chạy parallel.
- Đã sửa `.github/workflows/phase3-search.yml` cài mariadb-client/bubblewrap/python3 và bật user namespace chỉ trong CI VM; `scripts/validate-search-phase3.sh` chạy full regression với `--test-threads=1`. Shell syntax và git diff checks PASS.
- Không xóa test, không retry mù để che failure và không tính run failed là PASS. Hai file cấu hình CI được commit/push riêng ở 07cb042; Rust/Python production source giữ nguyên so với source efa84a1.

### Remote CI trên exact SHA cuối

Cả ba run sau checkout **07cb04276cd5d7a075012bbf2f44765addbefea8**; kết quả đọc trực tiếp bằng GitHub CLI sau khi completed:

| Workflow | Run | Kết quả |
| --- | --- | --- |
| ForgeRust ACP isolated runner | [48917215921](https://github.com/tienlavan77/rustforge/actions/runs/48917215921) | **SUCCESS** |
| ForgeRust Phase 3 Search Validation | [48917175911](https://github.com/tienlavan77/rustforge/actions/runs/48917175911) | **SUCCESS** |
| ForgeRust Phase 4 Edit Workspace and Publication Gate | [48917219320](https://github.com/tienlavan77/rustforge/actions/runs/48917219320) | **SUCCESS** |

ACP run hoàn tất lúc **2026-12-12T02:12:53Z**. Checkout SHA assertion, prerequisites, fmt/check, serial ACP/namespace contracts và full serial regression đều SUCCESS. Log xác nhận container MariaDB và network disposable được remove trong cleanup.

Trong **riêng step Full serial regression** của ACP run: **413 passed / 0 failed / 2 ignored**, **90 summaries**. Không cộng targeted steps hoặc các workflows khác vào aggregate này. Targeted agent unit 14 / CLI 1 / MCP 7 / file_read 2 là evidence riêng.

Ignored remote:
1. `codex_upstream_live_completion_mcp_and_cancel`: CI không có provider credential/consent; live PASS là run local riêng của Revision 10, không gọi đây là remote live PASS.
2. `migration_up_down_and_atomic_retry`: cần R6_ISOLATED_DATABASE_URL fresh riêng, chưa chạy; không tính PASS.

### Kết luận sau remote acceptance

- **Remote CI exact code/config SHA 07cb042: PASS**, thay trạng thái NOT RUN trước đó trong phạm vi ba workflows nêu trên.
- Báo cáo bổ sung này là thay đổi docs-only sau SHA đã nghiệm thu; không đồng nhất SHA commit report tiếp theo với SHA source/config đã test.
- **Toàn Phase 1/Revision 10 vẫn PARTIAL**: Claude live/contract còn blocked bởi prerequisite version; discovery trap/hooks/plugins full matrix, host UI approval, OS Ctrl-C và exhaustive live descendant accounting vẫn chưa được xác minh. Remote PASS không đóng thay các gate đó.


## Revision 11 — Claude fail-closed, PTY Ctrl-C và detached descendant accounting (2026-12-12)

Trạng thái: **PARTIAL toàn Phase 1**. Revision 11 bổ sung version admission Claude, PTY Ctrl-C evidence và descendant containment matrix. Claude live/discovery vẫn blocked đúng guard; không giả lập bằng Codex.

### Tóm tắt report trước khi bổ sung

Revision 10 đã có AgentRunner Linux namespace, gateway/MCP broker, Codex live completion/file_read/stream/cancel, Remote CI exact SHA `07cb042` PASS trên ba workflow và full local regression **413 passed / 0 failed / 2 ignored**. Các gap còn lại là Claude contract/live do Claude Code 2.1.314 thấp hơn minimum 2.1.328, external MCP/config discovery matrix, OS Ctrl-C thật và exhaustive detached descendant accounting. Giữ nguyên các bằng chứng và giới hạn đó; Revision 11 chỉ bổ sung các kiểm tra mới.

### Code và contract

- Thêm `src/cli/commands/agent_contract.rs`: probe Claude `--version` bằng executable thật, env sạch, stdout <=256 byte, timeout 10 giây; chỉ chấp nhận version >=2.1.328. Marker môi trường không thay thế probe.
- Sửa `agent.rs`: fail-closed Claude branch và lifecycle log `ctrl_c_received`; không mở Claude adapter/MCP khi contract discovery/runner chưa được xác minh.
- Thêm `tests/agent_claude_contract.rs`: forged marker bị reject; binary thật 2.1.314 trả unsupported_version trước spawn/model.
- Thêm PTY harness `tests/support/agent_pty.py` và test opt-in `codex_cli_real_pty_ctrl_c`: controlling terminal thật, gửi byte Ctrl-C, kiểm tra cancel/ack/leader/broker/scratch/pipe.
- Mở rộng `agent_runner_detached_exit_matrix`: descendant gọi setsid, thử escape filesystem, các mode success/error/timeout/cancel/caller-abort; kiểm tra inherited pipes đóng. Evidence phân biệt containment/PID namespace với host-wide reap.

### Evidence mới

| Boundary | Kết quả |
| --- | --- |
| Claude actual version | **PASS fail-closed**: local 2.1.314 bị unsupported_version; không spawn adapter/MCP/model |
| Claude forged marker | **PASS**: executable `true` + marker 999.0.0 vẫn bị reject |
| PTY Ctrl-C live | **PASS opt-in local**: Ctrl-C thật, cancel requested/acknowledged, cancelled result, leader exit, broker/scratch cleanup, stdout đóng |
| PTY accounting | **PASS trong phạm vi run**: 11 owned processes observed, 0 còn executing; không claim host-wide reap |
| Detached matrix | **PASS local** cho 5 mode; setsid descendant bị containment, escape ngoài namespace bị chặn, pipe đóng |
| Claude discovery | **NOT VERIFIED/BLOCKED**: upstream source vẫn mặc định settingSources user/project/local và merge user MCP/hooks; binary dưới minimum |

### Validation source cuối

- fmt/check/diff: PASS.
- Agent unit: **16 passed / 0 failed / 0 ignored**.
- CLI: **1 passed / 0 failed / 0 ignored**.
- Claude contract opt-in: **2 passed / 0 failed / 0 ignored**.
- MCP: **7 passed / 0 failed / 0 ignored**.
- file_read: **2 passed / 0 failed / 0 ignored**.
- PTY Ctrl-C opt-in: **1 passed / 0 failed / 0 ignored**, 19.06 giây.
- Full all-targets: **416 passed / 0 failed / 4 ignored**, **91 summaries**.
- Ignored: Claude version-only (đã chạy riêng), PTY (đã chạy riêng), Codex live (Revision 10 opt-in), migration test cần R6_ISOLATED_DATABASE_URL fresh.

### Acceptance còn lại

- PASS local: Claude version fail-closed, forged-marker denial, PTY Ctrl-C Codex, bounded lifecycle flags và detached containment matrix.
- NOT VERIFIED/BLOCKED: Claude upstream live/contract, external MCP/config discovery trap/hooks/plugins full matrix, host UI approval, exhaustive host-wide detached accounting/cgroup/subreaper.
- Remote CI Revision 10 exact SHA 07cb042 vẫn PASS; Revision 11 source chưa commit/push nên chưa có Remote CI SHA mới.
- Phase 1 vẫn **PARTIAL**, không dùng Codex/PTY evidence để đóng Claude/discovery/host-wide gates.

## Revision 12 — Claude discovery fail-closed, PTY evidence và acceptance matrix (2026-12-12)

Trạng thái: **PARTIAL toàn Phase 1**. Revision 12 xác nhận Claude version/contract fail-closed, bổ sung PTY/descendant evidence và rà soát upstream discovery. Không thể đóng Claude live/discovery vì binary hiện tại dưới minimum và upstream source còn merge user/project/local settings.

### Tóm tắt report trước khi bổ sung

Revision 11 đã ghi Claude thật 2.1.314 bị chặn trước spawn, forged marker bị từ chối, PTY Ctrl-C Codex PASS và detached containment matrix PASS trong phạm vi namespace. Full local regression Revision 11 đạt **416 passed / 0 failed / 4 ignored**. Remote CI Revision 10 trên SHA 07cb042 vẫn PASS. Các gap còn lại: Claude upstream contract/live, external MCP/config discovery, host UI approval và host-wide descendant accounting. Revision 12 giữ nguyên tất cả các giới hạn đó và bổ sung kiểm tra source/test mới.

### Code và discovery contract

- agent_contract.rs tiếp tục là boundary riêng cho Claude: probe binary thật bằng --version, env sạch, stdout bounded/timeout bounded; chỉ chấp nhận format X.Y.Z (Claude Code) và version >=2.1.328; không nhận version marker, prompt hay Codex result làm capability.
- agent.rs: Claude có executable thật thì probe version trước khi mở adapter/MCP; version hợp lệ vẫn trả profile_unavailable[claude] vì setting-source, discovery, permission và runner contract chưa được cưỡng chế; Ctrl-C log lifecycle giữ riêng ctrl_c_received, cancel và cleanup.
- Upstream Claude ACP source reference commit a2ed4e579da9f8b71350b4d4b0d598d5b0e9ae45 dùng settingSources=[user,project,local], merge user MCP/hooks/options và mcpServers trong session setup. Namespace mount không đủ để claim external discovery đã bị tắt.
- Không mở Claude live bằng binary 2.1.314, không tự nâng binary, không tạo MCP canary giả rồi gọi đó là upstream acceptance.

### Evidence mới

| Boundary | Kết quả |
| --- | --- |
| Claude actual version | **PASS fail-closed**: 2.1.314 trả unsupported_version; adapter/MCP/model không spawn |
| Forged marker | **PASS**: executable không phải Claude + marker version cao vẫn bị reject |
| Claude CLI smoke | **PASS negative**: exit 1, stdout rỗng, unsupported_version |
| PTY Ctrl-C | **PASS opt-in local**: Ctrl-C thật, cancel requested/acknowledged, cancelled result, broker/scratch cleanup, stdout đóng |
| Descendant matrix | **PASS local** cho success/error/timeout/cancel/caller-abort; setsid containment và pipe-close evidence |
| Host-wide reap | **NOT VERIFIED**: chỉ claim descendant containment trong PID namespace của run, không claim cgroup/subreaper/waitpid toàn host |
| Claude discovery | **NOT VERIFIED/BLOCKED**: source reference còn user/project/local settings và merge MCP/hooks; version local không đạt |

PTY evidence bounded: 11 owned processes observed, 0 executing sau deadline; không lưu raw transcript/stderr/provider key.

### Validation source cuối

- cargo fmt/check/diff: PASS.
- Agent unit: **16 passed / 0 failed / 0 ignored**.
- CLI: **1 passed / 0 failed / 0 ignored**.
- Claude contract opt-in: **2 passed / 0 failed / 0 ignored**.
- MCP: **7 passed / 0 failed / 0 ignored**.
- file_read: **2 passed / 0 failed / 0 ignored**.
- PTY Ctrl-C opt-in: **1 passed / 0 failed / 0 ignored**, 19.06 giây.
- Full all-targets: **416 passed / 0 failed / 4 ignored**, **91 summaries**.
- Python PTY helper AST: PASS; disposable schemas/roots: PASS cleanup.

Full ignored: Claude version-only opt-in (đã chạy riêng), PTY opt-in (đã chạy riêng), Codex live opt-in Revision 10, migration test cần R6_ISOLATED_DATABASE_URL fresh.

### Acceptance còn lại

- PASS local: Claude version guard, forged-marker denial, actual PTY Ctrl-C, detached containment matrix và full regression.
- NOT VERIFIED/BLOCKED: Claude upstream live/contract, user/project/external MCP canary behavior, hooks/plugins discovery denial, host UI approval, host-wide descendant accounting/cgroup/subreaper.
- Remote CI exact SHA 07cb042 vẫn PASS; Revision 12 source chưa commit/push nên chưa có remote run mới.
- Phase 1 tiếp tục **PARTIAL**. Không dùng Codex/PTY evidence để đóng Claude discovery hoặc host-wide security gates.
### Revision 12 follow-up — Claude 2.1.346 và discovery policy guard (2026-12-12)

- Claude CLI đã được cập nhật từ **2.1.314 lên 2.1.346**, vượt minimum `2.1.328`.
- Thêm `ClaudeDiscoveryPolicy` trong `agent_contract.rs`: profile ForgeRust yêu cầu `setting_sources=[]`, external MCP/hooks/plugins đều false; `require_adapter_evidence(false)` trả `claude_discovery_policy_unavailable`.
- Claude branch của CLI dùng policy này để giữ fail-closed dù version đã hợp lệ. Không dùng marker môi trường làm capability evidence.
- Unit policy/version: **2 passed / 0 failed / 0 ignored**; fmt/check/diff PASS.
- Máy hiện chưa có `claude-agent-acp` adapter upstream riêng để chạy contract/live hoặc canary discovery. Vì vậy không claim Claude live, MCP `tools/list`, hook/plugin denial hay user/project settings isolation.
- Claude upstream reference vẫn cho thấy `settingSources=[user,project,local]` và merge MCP/hooks; profile live tiếp tục BLOCKED tới khi adapter/runner cung cấp evidence cưỡng chế policy này.

Phase 1 vẫn **PARTIAL**.

## Revision 13 — Chuẩn bị adapter Claude upstream riêng (2026-12-12)

### Tóm tắt report trước khi bổ sung

Revision 12 đã nâng Claude Code thật lên **2.1.346**, vượt minimum `2.1.328`, đồng thời thêm `ClaudeDiscoveryPolicy` fail-closed với setting sources rỗng và tắt external MCP/hooks/plugins. Unit policy/version đạt **2 passed / 0 failed / 0 ignored**; fmt/check/diff PASS. Tuy nhiên máy chưa có executable upstream riêng `claude-agent-acp`, nên Claude live, MCP discovery, hooks/plugins denial và user/project settings isolation vẫn BLOCKED/NOT VERIFIED. Phase 1 tiếp tục PARTIAL.

### Phạm vi Revision 13 / Revision 13 scope

- Đọc và áp dụng kế hoạch cài đặt/pin `claude-agent-acp` upstream riêng; không dùng Claude CLI thường hoặc Codex ACP để giả lập adapter.
- Giữ `ClaudeDiscoveryPolicy` làm cổng fail-closed trước khi admit profile Claude; policy yêu cầu `setting_sources=[]`, external MCP/hooks/plugins đều false.
- Giữ version probe trên executable Claude thật; marker môi trường không được dùng làm capability evidence.
- Không tự cài package, tự đăng nhập, gửi prompt có phí, copy credential store hoặc đổi binary global khi chưa có upstream artifact và consent vận hành.
- Không có thay đổi production mới ngoài guard/policy đã được xác nhận trong Revision 12; source hiện tại đã được hậu kiểm bằng `code_search -> code_read` cho `ClaudeDiscoveryPolicy`, policy test và Claude branch trong `agent::execute`.

### Evidence và validation / Evidence and validation

| Gate | Kết quả / Result |
| --- | --- |
| `ClaudeDiscoveryPolicy` source/readback | PASS; checksum FileService `sha256:8c4bac9791f21f2a65279649ce1a7110a56a4b5367adbc1233708134132b3834` |
| Claude policy unit | PASS — **2 passed / 0 failed / 0 ignored** |
| Agent library unit | PASS — **17 passed / 0 failed / 0 ignored** |
| `cargo fmt --all --check` | PASS |
| `cargo check --all-targets` | PASS; chỉ có existing warnings |
| `git diff --check` | PASS |
| Claude Code version | PASS preflight theo bằng chứng Revision 12: **2.1.346 >= 2.1.328** |
| `claude-agent-acp` upstream executable | **BLOCKED** — chưa tồn tại artifact/path tuyệt đối đã pin trên máy |
| Claude ACP initialize/session/MCP/live completion/cancel | **NOT RUN** — không có adapter riêng để chạy hợp lệ |
| Remote CI exact SHA cho source Revision 13 | **NOT RUN** — source Revision 13 chưa commit/push |

### Kết luận acceptance / Acceptance conclusion

Theo Definition of Done của Revision 13:

- **Claude upstream adapter:** BLOCKED — thiếu artifact `claude-agent-acp`.
- **Claude contract/live:** NOT RUN.
- **Claude discovery isolation:** NOT VERIFIED/BLOCKED; upstream reference còn merge setting sources user/project/local và MCP/hooks nếu không có adapter policy cưỡng chế.
- **Phase 1:** vẫn **PARTIAL**.

Không dùng kết quả Codex, PTY hoặc unit policy để thay thế live Claude evidence. Khi operator cung cấp adapter upstream có path/version/revision/checksum rõ ràng, bước tiếp theo là chạy executable/preflight, ACP handshake, MCP canary, completion/file_read, cancel và cleanup matrix; chỉ sau đó mới có thể nâng trạng thái theo bằng chứng thực tế.