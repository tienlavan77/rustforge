# Phase N5 — Revision 1 Report

Ngày: 2026-12-12.
Kế hoạch: `docs/native-agent/phase-N5/revision-1.md`.
Plan SHA-256: `8140e0c389cbff1cae34ec34cdd4917eddf2c9db4053552f9fb00b7b0b6729f8`.

**Trạng thái: PASS local — đủ nghiệm thu N5 offline và bàn giao N6.**

## Tóm tắt kế thừa

Đã đọc báo cáo N4 Revision 4 trước triển khai. N4 đã có transport Anthropic Rust, NativeBridge, production BoundMcpSession, TurnRunner, receipt và cancellation/cleanup cho project-root lookup. N4 không chứng minh cancellation cho mọi thao tác DB/filesystem/domain. N5 giữ nguyên giới hạn đó và nối runtime hiện có ra CLI; không viết lại vòng lặp provider/tool.

Chưa có báo cáo N5 Revision 1 cũ để tổng hợp; đây là báo cáo đầu tiên của revision.

## Đã triển khai

- Parser nhận `native-anthropic`. Dispatcher chọn native sau validation prompt chung, trước mọi version/discovery gate, DirectProfile và adapter resolver ACP. Không đổi backend mặc định, không thêm backend selector từ environment, không fallback native ↔ ACP.
- Native preflight đọc credential runtime và model tường minh, dùng allowlist model độc lập đã compile. Endpoint production và API version pin tiếp tục do transport hiện có kiểm tra; production không nhận proxy/loopback tùy ý.
- Host chọn actor/project/profile qua biến môi trường tin cậy. Dùng lại control-plane pool loader, project metadata validation, quyền Admin trong MariaDB và catalog/readiness của NativeBridge → NativeConnection → BoundMcpSession. Thất bại dừng trước provider request; không chuyển sang text-only.
- Chỉ dùng catalog của logical server ForgeRust hiện có. Không discovery server ngoài, hooks, plugins, Claude Code settings hay executable ACP.
- Dùng TurnRunner cho stream, continuation, tool IDs, budget và cancellation. Output đi qua channel bounded tới stdout; diagnostic chỉ dùng mã lỗi cố định. Ctrl-C, timeout và sink lỗi đều đi qua cleanup.
- CLI chỉ trả thành công khi có terminal hợp lệ, output thành công và cleanup được xác nhận. `native_cleanup_unconfirmed` không được đổi thành thành công; khi có lỗi chính thì giữ cả lỗi chính và trạng thái cleanup.
- Bổ sung timeout cho shutdown pool do CLI sở hữu, tránh chờ vô hạn khi connection chưa được trả.
- Profile staged chỉ ghi overlay. Model không có `edit_commit`; CLI một lượt đóng/discard staging khi kết thúc, không tự apply lên disk và không hứa có thể review/apply sau khi session đóng.
- Route ACP `claude`/`codex`, version/discovery admission và child environment policy giữ nguyên so với workspace lúc bắt đầu.

## File và symbol thay đổi trong N5

| File | Nội dung |
| --- | --- |
| `src/cli/command.rs` | `AgentCommand::Run`: backend/help mới; giữ timeout mặc định 30 giây |
| `src/cli/commands/agent.rs` | `execute`, `dispatch`: native route riêng; seam crate-private cho test dispatcher |
| `src/cli/commands/mod.rs` | Đăng ký module handler native |
| `src/cli/commands/agent_native.rs` | File mới: `Binding::from_environment`, `preflight`, `bind`, `execute`, `run_prepared`, `close_pool`, `finish` |
| `src/modules/agent/mod.rs` | Cập nhật chú thích về entrypoint N5 |
| `src/modules/agent/bridge/tests.rs` | Cho helper fixture `index` dùng lại trong crate test; vẫn index qua parser/repository production |
| `src/modules/agent/anthropic/tests.rs` | Đăng ký module test N5 |
| `src/modules/agent/anthropic/tests/n5.rs` | 7 test native offline, DB disposable, HTTP/SSE thật và MCP production |
| `tests/agent_native_cli.rs` | Target integration mới: 3 test CLI subprocess thật |

Code mới/sửa có summary và mô tả function song ngữ Anh–Việt. Không thêm dependency hoặc migration cho N5. Các thay đổi dirty có sẵn từ phase trước được giữ lại.

## CLI và cấu hình thực tế

Cú pháp đã hỗ trợ:

```bash
forgerust agent run --backend native-anthropic --prompt '<prompt>' --timeout-secs 30
```

Đây là mô tả cú pháp, **không phải bằng chứng đã gọi API Anthropic thật**.

| Cấu hình runtime từ host | Quy tắc |
| --- | --- |
| `ANTHROPIC_API_KEY` | Bắt buộc; transport từ chối thiếu/rỗng, control character, whitespace và giá trị không hợp lệ theo validator hiện có; không có flag chứa key |
| `FORGERUST_CLAUDE_MODEL` | Bắt buộc, phải nằm trong allowlist bên dưới |
| `FORGERUST_CLAUDE_BASE_URL` | Có thể bỏ trống biến; nếu đặt, phải đúng `https://api.anthropic.com/v1/messages` |
| `FORGERUST_NATIVE_ACTOR_ID` | ID dương, user active có role Admin được kiểm tra tại DB |
| `FORGERUST_NATIVE_PROJECT_ID` | ID dương, project/metadata/catalog phải xác minh được |
| `FORGERUST_NATIVE_PROFILE` | `read_only` mặc định hoặc chọn rõ `staged`; giá trị khác bị chặn |
| `--timeout-secs` | Phải lớn hơn 0; native cap 120 giây cho toàn turn, không cấp lại theo mỗi continuation |

Allowlist độc lập: `claude-sonnet-4-5-20250929`, `claude-haiku-4-5-20251001`, `claude-opus-4-5-20251101`. Quyền truy cập các model bằng tài khoản thật chưa được kiểm chứng.

API version vẫn `2023-06-01`; max_tokens của CLI native là 4096. Giữ budget request/idle của transport và cleanup 10 giây hiện có. Pool shutdown cũng có budget hữu hạn 10 giây. Không expose `direct_text_only` trong CLI N5.

## Bằng chứng kiểm thử

Chỉ chạy test thuộc phần thay đổi; dùng lại Cargo cache/incremental, không cargo clean hoặc full suite.

| Lệnh trên diff chốt | Kết quả |
| --- | --- |
| `cargo test --lib native_n5_ -- --test-threads=1` | **7 passed / 0 failed / 0 ignored** |
| `cargo test --test agent_native_cli native_n5_ -- --test-threads=1` | **3 passed / 0 failed / 0 ignored** |
| `cargo test --test agent_acp direct_profiles_refuse_unverified_isolation_before_spawn -- --test-threads=1` | **1 passed / 0 failed / 0 ignored** |
| `cargo test --test agent_claude_contract claude_rejects_forged_version_marker -- --test-threads=1` | **1 passed / 0 failed / 0 ignored**; 1 test live khác ngoài filter |
| `cargo check --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

Tổng test được chọn thực sự chạy: **12 passed, 0 failed, 0 ignored**. Hai test ACP được chọn vì parser/dispatcher dùng chung thay đổi; không chạy lại ma trận N4 vì transport/bridge/receipt/cleanup semantics cũ không bị sửa. Hai warning dead-code cũ ở project repository và CodeCacheEntry vẫn tồn tại.

Các ca native đã chứng minh:

- CLI subprocess thật nhận backend mới, chạy được preflight khi adapter env unset hoặc chứa sentinel không được thực thi; native config lỗi không đi vào ACP. Có biến native vẫn giữ đường lỗi ACP cũ.
- Thiếu/sai key, model ngoài allowlist, endpoint bị cấm, timeout 0 và binding thiếu đều fail closed, diagnostic không lộ sentinel. Host binding từ chối actor sai, project sai, catalog thiếu và metadata sai.
- Ca tích hợp dùng **parser/dispatcher CLI production trong process test**, inject fake provider tại boundary native; handler dùng `bind`/`run_prepared` thật và **BoundMcpSession production trên MariaDB schema disposable**. Không thay toàn bộ handler bằng stub, không mở endpoint fake qua production config.
- Năm request HTTP/SSE giả đi qua tìm symbol → code_read có checksum → file_read range → tool lỗi phục hồi được → staging → overlay readback → end_turn. Result giữ đúng tool_use_id; catalog staged đủ 11 tool, không có edit_commit. Text stream tới sink terminal, disk không đổi khi đóng CLI.
- Project override từ model là lỗi permission terminal; không đọc hoặc sửa dữ liệu project khác.
- Cancel được đồng bộ bằng oneshot sau khi fake HTTP nhận request, không đoán bằng sleep. Deadline và sink lỗi đóng stream/session; close idempotent; disk không đổi.
- Mapping cleanup Unconfirmed không trả thành công và giữ lỗi chính. Test pool giữ connection thật chứng minh shutdown có deadline và báo Unconfirmed thay vì chờ vô hạn.

Trong lúc phát triển, fixture từng gửi ba tool trong một batch và bị N4 continuation reservation từ chối. Đã sửa fixture dùng batch tối đa hai tool; **không tăng hoặc bỏ quota production**. Các lượt trước có lỗi fixture đã được sửa; kết quả cuối là bảng ở trên.

Schema/root của các test thành công được cleanup qua fixture. Hai schema/root còn lại từ lượt fixture lỗi đầu cũng đã xác minh bằng tên schema, root chính xác và toàn bộ source/sample fingerprint trước cleanup; chỉ drop từng schema sở hữu được chỉ định, không wildcard database cleanup. Helper tạm đã xóa khỏi source tree; artifact tạm nằm trong `.forgerust/tmp`.

## Ranh giới và bàn giao

- **N5 PASS local** cho routing, preflight, integrated production MCP với fake provider, output và cleanup tại boundary CLI mới.
- Ca integrated là in-process parser/dispatcher + HTTP/SSE loopback; nhóm CLI subprocess thật kiểm tra parser/config/routing. Không gộp chúng thành bằng chứng API Anthropic thật hoặc nghiệm thu UI terminal bên ngoài.
- Chưa chứng minh tài khoản/model thật, billing, production network/provider behavior hoặc UI live; thuộc N6.
- Không claim mọi query DB, parser, filesystem hoặc domain operation đều cancellable. Giới hạn N4 project-root lookup tiếp tục giữ nguyên.
- Cleanup Unconfirmed là failure an toàn; không retry/replay/implicit commit và không suy completion từ TCP EOF hay task drop.
- Full project suite: **NOT RUN theo yêu cầu**. Live Anthropic, Remote CI, commit/push: **NOT RUN**. N7 vẫn cần remote evidence gắn exact source SHA.
- CLI cài trong `~/.local/bin` chưa được thay thế trong lượt này; build/check/test dùng workspace.

## Evidence điều hướng source

Đã dùng skill `forgerust-coder` và `rust-best-practices`; tìm Rust bằng code_search rồi code_read với expected SHA-256 có prefix `sha256:`. Với method/helper chưa được index thành symbol riêng, đọc qua FileService file_read. Đã kiểm tra lại sau khi index cập nhật; các lượt đọc chốt của dispatcher/runtime/pool cleanup báo stale_against_expected=false và stale_against_index=false.

Checksums chốt:

- `src/cli/commands/agent.rs`: `feedf842328b47f41c2b29ae4cf1b6e8d6da0aab828164d373c2bedecbcb5b26`.
- `src/cli/commands/agent_native.rs`: `96475f4707eddee04824e859e47fc90ebdfdcfc512c0e87d32fcd156cdb1ae55`.
- `src/modules/agent/anthropic/tests/n5.rs`: `dcfe242634be0f03c8daa449edd857c9bc1d234bc4b612f414268c9fd63d23f8`.

Báo cáo ghi qua FileService, không chứa credential, raw transcript hoặc nội dung project thật.
