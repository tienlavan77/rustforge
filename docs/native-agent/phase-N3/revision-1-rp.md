# Native Agent — Phase N3, Revision 1 Report

Ngày: 2026-12-12.
Plan: `docs/native-agent/phase-N3/revision-1.md`.
Trạng thái: **PASS local / COMPLETED N3 trong phạm vi tích hợp native tool bridge; đủ bàn giao N4.**

Plan SHA-256 lúc bắt đầu: `b1fafa6b824266019270c6c63e2bb71585332da9ab437319fbabb3f61ca8786b`.
Plan SHA-256 khi bàn giao: `c86e1a99288653c576e416eeb033fed41f2162346c9616006e38b16113559617`.

Đã đọc lại bản mới trước khi ghi báo cáo: phần validation được đổi sang test hẹp, giữ incremental và không yêu cầu full suite mặc định; phạm vi chức năng N3 không đổi. Các lượt CARGO_INCREMENTAL=0/full bên dưới đã thực hiện theo bản hướng dẫn trước, không phải quy trình khuyến nghị của mục 8 hiện tại. Không chạy thêm Rust tests chỉ vì cập nhật tài liệu.

## Tóm tắt tình trạng trước revision

Chưa có `phase-N3/revision-1-rp.md` khi bắt đầu; đây là báo cáo đầu tiên của N3.
Đã đọc báo cáo N2 revision 2: transport HTTP/SSE và cancellation phía client đạt local, với 15 native tests và full suite 432 passed / 0 failed / 4 ignored ở lần chạy N2. Những con số đó chỉ là lịch sử, không dùng làm evidence N3. Khi đó chưa có native MCP dispatch, project-bound FileService hay staged overlay.

## Triển khai N3

- Thêm `NativeBridge` nội bộ: kiểm tra user active và role Admin từ MariaDB khi tạo, kiểm tra lại trước từng operation; project được host chọn và bind vào session. Không nhận authorization từ role/model payload.
- Thêm `NativeConnection` là child module của `BoundMcpSession`: dùng endpoint loopback đã xác thực, initialize/tools-list thật, kiểm tra profile/catalog/readiness, rồi gọi production `agent_reader_request -> handle_request -> run_tool`. Không tạo MCP dispatcher/catalog riêng.
- Schema gửi cho Anthropic lấy nguyên từ registry session và sắp xếp deterministic. Profile read-only có đúng 4 tool; staged có 11 tool. `edit_commit` không nằm trong enum/capability model; `HostEditControl` được trả riêng cho trusted host.
- `NativeSession` tiếp tục quản lý correlation session/turn/request, quota, tickets dùng một lần và provider-ID replay. Bridge chỉ dispatch sau stop `tool_use`, chạy batch tuần tự; result giữ host correlation riêng và chỉ project thành `ContentBlock` cho request gốc.
- Không cho arguments override actor/project/session/workspace/transaction/root/server/token/credential/approval. Schema validation và path/data guards tiếp tục chạy tại dispatcher production.
- Tool response có error được thay bằng `native_tool_failed`; không chuyển raw DB/path/operation diagnostics cho provider. Result vượt 64 KiB fail trước continuation. MCP request frame/response vẫn bounded, handshake có timeout; cancel/deadline lỗi đóng session để tránh reuse connection đang dở.
- Read/search/grep qua dispatcher hiện có: FileService, shared search/index/cache, checksum/current evidence và path/no-follow policy được giữ.
- Staged edits dùng đúng EditWorkspace/FileService và approval policy hiện có. Không implicit commit; host mới có thể review/approve/commit. Close/drop/revoke bỏ staging; checksum conflict không overwrite.
- Tách giới hạn 11 tool definitions khỏi quota 8 content blocks; không nới quota SSE/message blocks của N2.

Bridge không giữ thêm EditContext/DB lock qua await. Gate serialize của `BoundMcpSession/EditContext` là policy production đã có và được tái sử dụng nguyên trạng; N3 không sửa lifecycle/approval semantics của ACP.

## File thêm/sửa trong N3

| File | Thay đổi |
| --- | --- |
| `src/modules/agent/bridge.rs` | Host admission, correlated queue, production dispatch, bounded/redacted result, cleanup |
| `src/modules/agent/bridge/tests.rs` | Disposable MariaDB native bridge acceptance |
| `src/modules/mcp/agent_session/native.rs` | Native-only authenticated connector |
| `src/modules/mcp/agent_session.rs` | Khai báo/re-export child connector và cập nhật summary; không sửa ACP handler |
| `src/modules/agent/contract.rs` | Staged tool mapping và argument scope guards |
| `src/modules/agent/anthropic/payload.rs` | Giới hạn catalog độc lập content blocks |
| `src/modules/agent/anthropic/tests.rs` | Nối test module mới, cập nhật summary |
| `src/modules/agent/anthropic/tests/native.rs` | Fake HTTP → real MCP → Anthropic continuation |
| `src/modules/agent/mod.rs` | Nối bridge nội bộ |

Code có summary và function docs song ngữ Anh/Việt. Không thêm public CLI/backend route trong N3.

## Evidence mới

Tám tests mới cùng N1/N2 regression kiểm tra:

- Catalog 4/11 tool, staged payload encode, direct-text rejection và không có model commit capability.
- Production `code_search` từ source qua parser/index repository; `code_read` với symbol/checksum; `code_grep`; FileService range read giữ source/total-lines/next-line/next-byte-offset.
- Project A không tìm thấy symbol riêng của B; session khác cùng project không thấy overlay.
- Traversal, absolute/outside-root path, symlink tới project B, missing file, sai schema và quá giới hạn bị chặn/redact.
- Actor không tồn tại/inactive/thiếu Admin, role bị revoke và project không tồn tại bị từ chối.
- Khi EOF làm turn thất bại, turn mới xóa payload queue của turn cũ; queued mutation cũ không được dispatch sang turn sau.
- Sai session/request, request cũ, duplicate provider-ID, dispatch lại batch và result projection sang request khác bị chặn.
- Staged content/diff thấy thay đổi nhưng disk giữ nguyên trước approval; sai approval session/review, approval hết hạn và concurrent checksum conflict không commit; approval host đúng mới commit qua FileService.
- Cancel/deadline trước invocation, provider failure/EOF, drop/disconnect, revoke và session expiry không commit staging.
- Fake Anthropic HTTP/SSE phát `file_read`, đi qua MCP production rồi trả `tool_result` đúng provider ID; request continuation giữ assistant/user order và provider nhận được content disk thật của disposable project.

Fixture tạo/đọc/ghi/xóa project data bằng FileService. Riêng symlink độc hại được dựng bằng syscall metadata trong fixture để thử no-follow; native runtime không dùng filesystem trực tiếp. Không chèn graph edges bằng SQL. Setup ready metadata dùng project-scoped SQL sau khi parser/index repository đã persist source thật.

Giới hạn evidence: cancellation giữa operation domain đang chạy không được claim là transactional rollback; orchestration/operation cancellation sâu hơn thuộc N4. Các test cancel/deadline N3 chứng minh policy trước invocation và cleanup session/overlay, tách khỏi HTTP cancellation của N2.

## Validation trên source cuối

Các lệnh test dưới đây chạy với `CARGO_INCREMENTAL=0` theo mục validation của plan lúc bắt đầu. Lượt cuối dùng cùng target directory, database disposable riêng và `TMPDIR/TMP/TEMP` trỏ vào scratch thuộc project.

| Kiểm tra | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| `cargo test --lib modules::agent -- --test-threads=1` | 23 | 0 | 0 |
| `cargo test --lib agent -- --test-threads=1` | 40 | 0 | 0 |
| `cargo test --test agent_mcp -- --test-threads=1` | 7 | 0 | 0 |
| `cargo test --test file_read -- --test-threads=1` | 2 | 0 | 0 |
| `cargo test --test agent_acp -- --test-threads=1` | 1 | 0 | 0 |
| `cargo test --all-targets --no-fail-fast -- --test-threads=1` | **440** | **0** | **4** |

Full aggregate có **91 suite summaries**, exit code **0**. Đây là số liệu của một lượt chạy hoàn chỉnh trên source cuối, không cộng dồn các targeted runs hoặc sao chép N2.

- `cargo fmt --all`, `cargo fmt --all --check`: PASS.
- `git diff --check`: PASS.
- `cargo check --all-targets`: PASS.
- Migration trên disposable schema: PASS.
- Warnings còn có sẵn: `find_by_slug`, cache `inserted_at`, unused variables/mut trong các test cũ và dependency `rpassword`. Không nới lint hoặc bỏ test để làm xanh.

Log source cuối: `.forgerust/tmp/native-n3-acceptance-5f8ff8e0b4404bb2a4cfa12188f835ba/`, gồm `fmt.log`, `diff.log`, `check.log`, `migrate.log`, `agent.log`, `agent-filter.log`, `agent-mcp.log`, `file-read.log`, `agent-acp.log`, `all-targets.log`.

Bốn ignored giữ nguyên:

1. `claude_actual_version_admission`: operator-selected executable, version-only opt-in.
2. `codex_cli_real_pty_ctrl_c`: live/runtime/profile opt-in.
3. `codex_upstream_live_completion_mcp_and_cancel`: live gateway/runtime/profile opt-in.
4. `migration_up_down_and_atomic_retry`: cần `R6_ISOLATED_DATABASE_URL` trên schema fresh.

Ignored không được tính là PASS, không phải evidence live provider.

### Lịch sử kiểm tra và lỗi đã xử lý

- Lượt native đầu: **19 passed / 1 failed / 0 ignored**, do fixture concurrent write chưa truyền expected checksum mà FileService yêu cầu. Đã sửa fixture dùng checksum của base; không làm yếu FileService.
- Một lượt full bị ngắt, không có aggregate hoàn chỉnh. Trước khi ngắt đã quan sát `agent_stream_before_completion_cancel_and_descendants` báo FAILED; không có failure summary đầy đủ nên không kết luận nguyên nhân. Sau đó test này PASS khi chạy riêng, trong lượt full 439 và trong lượt full cuối 440. Không sửa hoặc vô hiệu hóa ACP test. Sự kiện không tái hiện vẫn được giữ ở đây để theo dõi.
- Lượt full trước sửa guard hàng đợi qua EOF: **439 passed / 0 failed / 4 ignored**, 91 summaries. Log: `.forgerust/tmp/native-n3-final-2eda7bdf8cc84880baf29770354d6efb/all-targets.log`. Đây là snapshot trước sửa cuối, không dùng thay kết quả 440 của source cuối.
- Review phát hiện payload tool còn nằm trong queue khi EOF đưa session về Failed. `begin_turn` nay xóa queue của terminal predecessor sau khi được state machine cho mở turn mới. Test mới `native_failed_turn_drops_queued_mutation` chứng minh edit bị bỏ không chạy ở turn sau.
- Source cuối đã chạy lại các kiểm tra trong bảng trên sau thay đổi này. Các lần chạy trước không được gom thành một aggregate tổng hợp.

## Disposable resource cleanup

- Schema lượt đầu: `forgerust_mcp_test_n3_9311ac29dc9649a1ae4eb26cbd97be4a`: đã cleanup sau khi ngắt.
- Schema lượt full trước guard cuối: `forgerust_mcp_test_n3_023826c132844a9aac6d2ac46fb948ec`: đã cleanup.
- Schema acceptance cuối: `forgerust_mcp_test_n3_5d79cfc5255e45b0be6e9935dd52c962`: đã cleanup sau exit 0.
- Fixture thất bại ban đầu để lại schema `forgerust_mcp_test_1fe82c2cc6a1484aaf22f0e8ecb615fd`: đã xác minh actor/root chính xác, xóa root bằng FileService rồi mới drop đúng schema đó. Helper dùng một lần đã được xóa qua FileService; không nằm trong source bàn giao.
- Query kiểm tra sau cùng trả `owned_schemas_remaining: []` cho đúng bốn schema trên. Không wildcard-drop hoặc xóa database ứng dụng.
- Các native fixture thành công tự remove project root qua FileService, đóng pool và drop schema UUID mà fixture sở hữu. Endpoint/session cleanup dùng `BoundMcpSession.close/Drop`; không mở provider subprocess trong native bridge.
- Chỉ giữ log/artifact kiểm thử trong `.forgerust/tmp`. Không dừng worker/server của người dùng để làm các test này.

## Search và source integrity

Đã dùng `code_search -> code_read(expected_sha256)` xuyên suốt và kiểm tra lại sau edit cho NativeBridge, BridgeResult, NativeConnection, continuation tests, failed-turn regression, MCP profile/catalog và FileService read path. Related graph trả rỗng ở các lookup đã dùng; không suy diễn caller/callee từ tên. Một số impl methods không được index riêng và file staged ban đầu trả `staged_file_unindexed`; các excerpt đó được đọc bằng `file_read` qua FileService, không bypass bằng source read trực tiếp.

HEAD nền: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`, branch `ci/phase3-search-validation`. Tree đã dirty/untracked từ ACP/N1/N2 khi bắt đầu và vẫn dirty; không commit/push. Không claim các file ACP đã trùng HEAD: thay đổi cũ được giữ nguyên, N3 không chỉnh routing/runner/broker/ACP tests.

SHA-256 source cuối:

| File | SHA-256 |
| --- | --- |
| `src/modules/agent/bridge.rs` | `ccfd12d37849c27aa738da5a022c395c7f963ac68f840b5316d337013d640a45` |
| `src/modules/agent/bridge/tests.rs` | `984565dc399352c37e0614b93dab377b6d0bee85148e1312f7abde00e269b70b` |
| `src/modules/agent/anthropic/tests/native.rs` | `b162128e24e9623e08bc0b5fc90c41f3b589897240e1fe63f011d3d6238d9095` |
| `src/modules/agent/contract.rs` | `fbfb4b2d5521867a3ccc0a20c99763fd6306224afa8507467137bb2d2711324f` |
| `src/modules/agent/anthropic/payload.rs` | `746e6ceec6027bc7c7789ed78e57dbdd358f92ed88ad8d5999339ab34a99e67d` |
| `src/modules/agent/anthropic/tests.rs` | `4814d12556c8636d884acd58661afecef7523a65fa1dfbdedad6262821c1109f` |
| `src/modules/agent/mod.rs` | `ffd7627f1fe7caa25a61f370a2b9c1168c0e6d88df86f4cc45c56ead1cc81a14` |
| `src/modules/mcp/agent_session.rs` | `78a131b5174790ae6b2579c70c6fc4c2ea3d71f9ea6de0581643e84d6d8b3eba` |
| `src/modules/mcp/agent_session/native.rs` | `c099fb4ef5cb860aba605bbcccf0c6979d2253fb2813dc56a3ba0d0d29ffcb9e` |

Boundary production giữ checksum như khi bắt đầu:

- `src/modules/mcp/server.rs`: `83a2286b8f27f16eb38e266e17db6439fd62bbe656e58998281cd509dfedc94e`.
- `src/modules/mcp/agent_edits.rs`: `dc2b2c04f80f8ab46e691ac5ae2b85c363b5ae3b8d037cfcb927cc5a7f11a1ee`.

`agent_session.rs` chỉ thêm khai báo/re-export child connector và sửa summary; các ACP methods/handler giữ nguyên. Anthropic transport/decoder và N1 tests cũng giữ checksum N2.

## Nghiệm thu và bàn giao

**Đủ nghiệm thu local N3 và chuyển N4**: production MCP dispatch, host authorization/correlation, project isolation, FileService read/index/cache, staged overlay, host approval, checksum conflict, bounded/redacted results và fake Anthropic continuation đều có evidence mới.

Không còn hạng mục chức năng N3 đang để TODO. Các phần sau **out of scope / NOT RUN trong N3**, không được coi là đã nghiệm thu:

- Agent orchestration loop và operation cancellation sâu hơn: N4.
- Public CLI/backend native routing: N5.
- Live Anthropic API/paid smoke: N6.
- OpenAI/Codex native và Claude Code parity.
- External host/live ACP discovery, Remote CI, commit/push.

Không dùng local fake HTTP hoặc các ignored tests để claim live acceptance.
