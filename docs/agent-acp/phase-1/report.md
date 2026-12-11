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
