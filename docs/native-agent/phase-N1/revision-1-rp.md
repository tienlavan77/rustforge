# Native Agent — Phase N1, Revision 1 Report

Date / Ngày: 2026-12-12.
Status / Trạng thái: **N1 COMPLETED / PASS local — đủ điều kiện bàn giao N2 trong phạm vi contract offline.**

## Tóm tắt trước khi ghi báo cáo / Previous status

Chưa tồn tại report N1 revision-1-rp.md; đây là báo cáo đầu tiên. Đã đọc báo cáo N0: N0 PASS trên HEAD `303bdf1ff7fd5f18fccfe567e387b5e234fa5641` cùng dirty working tree/untracked source, 340-file manifest và targeted offline tests; ACP Phase 1 vẫn PARTIAL. N0 không chạy full regression và không chứng minh Claude live/discovery. Các bằng chứng đó được giữ riêng với validation N1 mới dưới đây.

No prior N1 report existed. N0 froze a dirty-tree ACP baseline; it did not establish native functionality or complete Claude live/discovery acceptance.

Nguồn kế hoạch: [revision-1.md](revision-1.md), checksum `87b7c5c4fdac6df1d9e22afdd419ede9ca5f697c1d69b5cea49383e0031239a6`.

## Baseline và phạm vi / Baseline and scope

- Branch: `ci/phase3-search-validation`.
- HEAD trước/sau: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`.
- Source được test là HEAD + dirty tree/untracked files đã ghi ở N0, cộng bốn file N1 liệt kê dưới đây; không claim riêng commit HEAD có implementation này.
- Trước N1, toàn bộ 340 source/test/config trong manifest trùng N0. Không stash/reset/revert hoặc ghi đè thay đổi có sẵn.
- Rust/Cargo 1.100.0; bubblewrap 0.12.0; Python 3.15.2; Node v26.12.1.
- Áp dụng skills forgerust-coder và rust-best-practices cùng integrity references.
- Không thay parser CLI, dispatcher, ACP execute, adapter mapping, broker/namespace, config hoặc acceptance ACP. Không cài adapter, chạy prompt live, commit/push hay Remote CI.
- Chỉ thêm module crate-internal; chưa public entrypoint. Allow dead_code có giải thích tại module vì N1 chưa nối N2–N5.

## Files triển khai / Implemented files

| File | Trách nhiệm / Responsibility |
| --- | --- |
| src/modules/mod.rs | Thêm duy nhất khai báo pub(crate) mod agent. |
| src/modules/agent/mod.rs | Module nội bộ contract và tests; chưa expose CLI/transport. |
| src/modules/agent/contract.rs | Typed identity, host context, provider/event/error/bounds contract và session state machine. |
| src/modules/agent/tests.rs | Fake provider scripted và tám tests offline deterministic. |

Mọi file/function mới có mô tả Anh–Việt. Các file được tạo/sửa qua MCP EditWorkspace/FileService; cargo fmt dùng theo lệnh revision. Formatter không đổi file ACP hoặc source ngoài bốn file trên.

All new code has bilingual module/function documentation. No dependency was added.

## Contract đã hoàn thành / Implemented contract

- NativeBackend chỉ có Anthropic; không executable/endpoint selection hoặc abstraction cho OpenAI.
- SessionId, TurnId, RequestId và ToolCallId riêng biệt, UUID do host cấp; không deserialize context từ model.
- Mỗi session chỉ một turn active; continuation sau tool result dùng request ID mới trong cùng turn.
- Envelope kiểm tra đầy đủ session/turn/request. Ticket result gắn host call ID + correlation; pending result nhận đúng một lần.
- State Active, WaitingForTools, Completed, Failed, Cancelled, TimedOut. ToolUse là chờ, không success. EndTurn chỉ hoàn tất khi không còn pending. EOF/unsupported stop không thành success.
- Terminal bất biến với event muộn/lặp. Cancel lặp là no-op; timeout không thay outcome terminal đã có.
- ProviderEvent tách TextDelta/ToolCall/Stop/Failure/Eof với host result/cancel. ToolArguments bắt buộc JSON object hoàn chỉnh; chặn host-scope override fields trước lưu bytes.
- Error hữu hạn Config/Credential/Protocol/Correlation/Limit/Tool/Permission/Provider/Transport/Timeout/Cancelled. Debug/Display không lưu/in raw error, text, argument, prompt, endpoint hoặc secret.
- ToolBoundary::DirectTextOnly không có project/tool binding. ForgeRust context yêu cầu actor/project khác 0, readiness và catalog không rỗng/không trùng.
- Tool catalog contract chỉ biểu diễn FileRead/CodeRead/CodeSearch/CodeGrep; không biểu diễn edit_commit, arbitrary server/token/transaction override.
- NativeProvider nhận request host/correlation/context và cooperative cancellation; NativeEventStream trả từng event. FakeProvider/FakeStream chỉ tồn tại trong tests, không socket, secret, process hoặc sleep.

HostContext::authorized nhận binding đã được host authorize; đây là **contract precondition**, không thay production authorization hoặc registry readiness. N3 phải nối và xác minh bằng domain authorization/catalog/FileService hiện có.

HostContext is a trusted host contract, not a new authorization implementation. No native production MCP dispatch is exposed by N1.

## Quota / Limits

| Budget | Default |
| --- | --- |
| Byte mỗi event hoặc host result | 65,536 |
| Tổng byte accepted mỗi turn, gồm tool IDs/arguments/results | 1,048,576 |
| Tổng số accepted event/result mỗi turn | 256 |
| Pending tool calls | 8 |
| Provider tool label | 1–256 byte, không control characters |

State chỉ giữ counters, IDs, pending tickets và provider labels bounded; không giữ text delta hoặc raw tool payload. Arguments được kiểm tra length trước parse/copy. HTTP/SSE pre-allocation bounds thuộc N2; N1 không claim đã bảo vệ network decoder.

## Tests contract / Contract tests

Tám tests mới PASS:

1. native_contract_scripted_turn: delta → call hoàn chỉnh → ToolUse → host result → fresh request → EndTurn; chưa completion ở delta đầu.
2. native_contract_binding_and_catalog: thiếu/không ready/duplicate catalog, invalid actor/project, text-only và tool ngoài catalog bị từ chối.
3. native_contract_correlation_and_replay: sai session, request cũ, turn cũ, call label trùng, host result sớm/sai/replay.
4. native_contract_stops_and_eof: EOF, unsupported stop, ToolUse không pending và EndTurn khi còn pending không thành công.
5. native_contract_cancel_timeout_and_failure: terminal immutable, late event/result denial, cooperative stream cancellation idempotent.
6. native_contract_complete_arguments_and_redaction: JSON fragment/nonobject/trailing data, host-scope overrides và sentinel redaction.
7. native_contract_default_limits: event, tổng byte turn, số event, pending calls và arguments ở biên mặc định/over-limit.
8. native_contract_result_budget_and_config: result quá quota, pending cleanup khi limit failure và cấu hình quota sai.

Fixture chỉ chứng minh contract. Không chứng minh Anthropic API, MCP execution native production, HTTP cancellation hoặc cleanup process/network thật.

## Validation trên source cuối / Final-source validation

Các check/test Cargo đặt CARGO_INCREMENTAL=0; tests serial --test-threads=1.

| Lệnh / Command | Exit | Passed | Failed | Ignored |
| --- | --- | --- | --- | --- |
| cargo fmt --all rồi cargo fmt --all --check | 0 | N/A | N/A | N/A |
| git diff --check | 0 | N/A | N/A | N/A |
| cargo check --all-targets | 0 | N/A | N/A | N/A |
| cargo test --lib modules::agent -- --test-threads=1 | 0 | 8 | 0 | 0 |
| cargo test --lib agent -- --test-threads=1 | 0 | 25 | 0 | 0 |
| cargo test --test agent_acp -- --test-threads=1 | 0 | 1 | 0 | 0 |
| cargo test --test agent_mcp -- --test-threads=1 | 0 | 7 | 0 | 0 |
| cargo test --test agent_runner_live -- --test-threads=1 | 0 | 0 | 0 | 2 |
| cargo test --test agent_claude_contract -- --test-threads=1 | 0 | 1 | 0 | 1 |
| cargo test --test file_read -- --test-threads=1 | 0 | 2 | 0 | 0 |
| cargo run --bin forgerust -- migrate, disposable base schema | 0 | N/A | N/A | N/A |
| cargo test --all-targets --no-fail-fast -- --test-threads=1 | 0 | **425** | **0** | **4** |

Full aggregate lấy từ **91 test-result summaries trong một full run**, không cộng targeted tests vào tổng. Library full run 160 passed / 0 failed / 0 ignored. Existing repository warnings vẫn còn; không sửa ngoài scope.

Ignored trong full run:

- claude_actual_version_admission — opt-in executable version probe.
- codex_cli_real_pty_ctrl_c — explicit live consent/pinned runtime/profile.
- codex_upstream_live_completion_mcp_and_cancel — explicit live gateway consent/runtime/profile.
- migration_up_down_and_atomic_retry — cần R6_ISOLATED_DATABASE_URL trỏ fresh schema riêng.

Không bật --ignored hoặc --include-ignored. Ignored không tính PASS.

## Tài nguyên test / Test resources

- MariaDB local 127.0.0.1 với account test operator đã cấp quyền từ trước. Không ghi secret vào report.
- Base schema UUID mới do lượt N1 tạo, prefix forgerust_mcp_test_n1_; env DATABASE_URL/FORGERUST_DATABASE_URL/FORGERUST_MCP_TEST_DATABASE_URL trỏ disposable base. Fixtures isolated tạo và dọn schema riêng.
- Migration base trước full suite exit 0; drop đúng base schema sở hữu trong finally exit 0. Không xóa schema theo wildcard và không thao tác database nghiệp vụ.
- Scratch/TMPDIR và log dưới .forgerust/tmp/native-n1-4ac1517d598a4f9b9cf1321ae9dc8016/.
- Full run log 7.log; targeted regression 0.log–5.log; migration 6.log. Runtime artifacts không stage/commit.
- Không gửi model request, không cài adapter hoặc đọc credential store.

## Hậu kiểm checksum và navigation / Checksum and navigation verification

Đã dùng code_search(include_related=true) → code_read(expected_sha256) cho NativeSession, NativeError, ToolArguments và tests scripted/default limits; checksum index khớp source. Query method accept chưa có exact indexed method; dùng FileService file_read contract.rs lines 310–510 cho hậu kiểm method/state/guards. Không claim graph caller/test evidence khi related arrays rỗng.

Source checksums sau rustfmt và sau full regression:

| Path | SHA-256 |
| --- | --- |
| src/modules/mod.rs | 652a50cb369820bf8a074a905197e2dd41ded445e779d3cf500fc38e64a2b992 |
| src/modules/agent/mod.rs | 80ade26daedd81a39d227e16323c63ed13a6ce43d12005039f75588dcaafa24b |
| src/modules/agent/contract.rs | e0115cbf427a1c008777288d33e3aca66ddcc055e92675700ed40324004a773b |
| src/modules/agent/tests.rs | 174cbc3016d39c3973881a0564bbb2c935dba3c44fa051ec7db557f6a14bdf93 |

Trên 340 file pre-existing, chỉ src/modules/mod.rs đổi; 339 file còn lại giống baseline N0. Ba file agent mới nằm ngoài tập pre-existing. ACP parser/dispatcher/execute/runner/broker/namespace/session/FileService/tests/workflow và Cargo.toml/lock giữ checksum N0; không có ACP regression mutation.

## Bàn giao và giới hạn / Handoff and limits

**N1 PASS local / COMPLETED trong scope contract**; đủ bàn giao N2 triển khai Anthropic Messages HTTP/SSE theo contract.

- N2: transport/config/secret/retry và wire mapping chưa triển khai.
- N3: native MCP catalog bridge/production dispatch và authorization thực tế chưa triển khai.
- N4: orchestration live, cancel/timeout/resource cleanup thật chưa triển khai.
- N5: native CLI routing chưa mở; CLI hiện vẫn codex/claude ACP.
- Native OpenAI/Codex để phase sau theo plan mới.
- ACP acceptance vẫn PARTIAL; không dùng N1 fake tests để đổi Claude live/discovery status.
- Remote CI mới **NOT RUN**; không commit/push. CI lịch sử không xác nhận source N1 uncommitted.

N1 success proves internal contract behavior and offline regression only. It does not establish live native provider/MCP/cleanup acceptance.
