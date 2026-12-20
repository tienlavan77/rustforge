# Phase N5 — Revision 1: Đưa Claude native Rust ra CLI

**Trạng thái:** kế hoạch triển khai; chưa nghiệm thu N5. Căn cứ: [Native Agent Plan](../plan.md#phase-n5--cli-integration) và [bàn giao N4 R4](../phase-N4/revision-4-rp.md#bàn-giao-n5). N4 đã PASS local cho cancellation/cleanup của project-root lookup; không suy rộng sang mọi domain operation.

## 1. Hành vi cần có

| Backend chọn tại CLI | Đường chạy | Thay đổi ở N5 |
| --- | --- | --- |
| `native-anthropic` | ForgeRust Rust → Anthropic Messages API; tool chạy trong ForgeRust | Thêm route riêng, chọn tường minh |
| `claude` | Route Claude ACP hiện tại | Không đổi config, version gate, lỗi hay hành vi |
| `codex` | Route Codex ACP hiện tại | Không đổi config, admission, isolation hay hành vi |

CLI đích: `forgerust agent run --backend native-anthropic --prompt '<prompt>' --timeout-secs <seconds>`. Đây là cú pháp dự kiến cho N5, **không chạy mẫu này với API thật trong N5**. Profile integrated còn cần project được host chọn rõ qua đường cấu hình tin cậy; không để prompt quyết định project. Không tạo backend mặc định mới và không bổ sung lựa chọn backend từ env nếu CLI hiện chưa hỗ trợ.

**Native không dùng Claude Code CLI, ACP adapter, Node.js, `anthropic-sdk-rust` hoặc Managed Agents. Không fallback theo cả hai chiều.** Native Codex, đổi mặc định `claude` và quyết định giữ/bỏ ACP nằm ngoài N5.

## 2. Thứ tự triển khai

### A. Thêm route trước mọi xử lý riêng của ACP

- Mở rộng parser/help ở `src/cli/command.rs:94`. Giữ nguyên cách gọi cũ, timeout mặc định và validation chung cho `claude`/`codex`.
- Ở `src/cli/commands/agent.rs:19`, dispatch native ngay sau validation chung, trước Claude version/discovery gate, `DirectProfile`, `adapter_executable` và runner ACP. Tách handler native khỏi code runner ACP; không đưa `native-anthropic` vào adapter resolver.
- Chỉ native đọc cấu hình native. Không truyền key native vào cấu hình hoặc môi trường child của ACP; giữ cơ chế lọc env hiện có và kiểm thử bằng giá trị giả nếu chạm đường spawn. Không chia sẻ lựa chọn backend qua lỗi, credential, executable hay biến môi trường.

### B. Preflight native ở host, trước mở session hoặc gửi HTTP

- Dùng `ANTHROPIC_API_KEY` từ môi trường runtime cho transport Rust hiện có. Thiếu/rỗng/không hợp lệ trả lỗi credential; không đọc OAuth profile, Claude Code settings hay gọi chương trình đăng nhập. Không thêm flag chứa key.
- Model lấy từ cấu hình host (`FORGERUST_CLAUDE_MODEL`); yêu cầu model tường minh và kiểm tra theo allowlist độc lập. Không tự tạo allowlist từ chính giá trị operator nhập. Cấu hình sai bị từ chối local; quyền truy cập model thật chỉ kiểm chứng ở N6.
- Dùng endpoint production mặc định của transport; nếu nối `FORGERUST_CLAUDE_BASE_URL`, chỉ chấp nhận đúng giá trị theo validator đã có. Không chấp nhận host/proxy tùy ý; loopback fake chỉ được inject qua test seam. Giữ API version pin ở transport, không mở override trong N5. Không thay wire contract, retry policy hoặc model behavior để làm CLI routing.
- Kiểm tra timeout hữu hạn và áp dụng cap native hiện có theo một deadline cho cả turn, không cấp lại toàn bộ timeout ở từng request. Không sửa cap của ACP. Key, header, raw prompt/response, raw tool result/transcript và raw provider error không xuất hiện trong diagnostic, log hoặc report.

### C. Nối project/session và dùng lại runtime N2–N4

- Integrated: re-use đường host admission đã có để xác định actor, quyền, workspace/project và profile; tạo `BoundMcpSession` và native bridge theo cùng binding, chỉ cung cấp logical server `forgerust`. Session/correlation ID do host tạo; không cho tool args override scope. Nếu chưa tìm được project hoặc không xác minh được catalog/readiness, fail closed **trước request đầu tiên**. Không tạo đường xử lý FileService song song hay dùng runner ACP để lấy project context.
- Nếu expose `direct_text_only`, yêu cầu chọn tường minh và không nhận project/tools ở profile này; lỗi integrated không được chuyển sang text-only. Không auto-discover MCP ngoài, hooks, plugins hoặc settings.
- Dùng `TurnRunner` hiện có (`src/modules/agent/orchestrator.rs:107`) và production connector của `BoundMcpSession` (`src/modules/mcp/agent_session.rs:52`). Transport stream text/tool_use; orchestrator giữ budget, kiểm tra trạng thái, dispatch và trả `tool_result` đúng ID. Không viết lại loop tại CLI.
- `code_search` dùng index; `code_read` dùng symbol evidence/index-cache và checksum; `file_read` dùng FileService theo range, overlay trước disk. Mutation chỉ stage vào overlay; không expose `edit_commit` cho model, không thêm auto-approve hay đường ghi trực tiếp. Kết thúc lệnh không tự apply overlay; nếu CLI một lượt chưa có luồng host review thì không hứa có thể apply sau khi phiên đã đóng.

### D. Kết thúc lệnh và quan sát lỗi

- Stream text của agent ra stdout; stderr chỉ có diagnostic đã lọc. Chỉ `end_turn` hợp lệ cùng cleanup xác nhận mới exit thành công; đã có text không đồng nghĩa turn thành công.
- Nối Ctrl-C, deadline và lỗi sink/disconnect vào cancellation và bounded cleanup hiện có. Không thoát sớm bỏ qua cleanup, không sinh background task tách rời. Giữ revoke trước drain, receipt theo invocation và `Unconfirmed` khi thiếu chứng cứ. Cancel không phải rollback.
- Dùng error taxonomy có sẵn; status/lỗi CLI ổn định, phân biệt ít nhất config, credential, provider, tool/bridge terminal, cancellation, timeout và cleanup không xác nhận. Lỗi tool phục hồi được vẫn đi theo `tool_result`; không biến thành lỗi CLI nếu turn sau đó kết thúc hợp lệ. Nếu cả turn và cleanup thất bại, không che mất trạng thái cleanup gốc.

## 3. Kiểm tra hẹp — offline

Đặt tên test mới có prefix `native_n5_` trong target integration riêng `agent_native_cli`. Có thể dùng thêm unit test hẹp ngay cạnh dispatcher để inject fake transport/clock/signal; giữ seams ngoài production CLI. Không gọi provider thật; dùng fake key và scripted HTTP/SSE loopback hoặc fake provider ở boundary phù hợp. Ít nhất một ca phải đi qua CLI dispatch thật và production `BoundMcpSession` trên fixture disposable, không thay cả handler bằng stub.

| Nhóm | Bằng chứng cần có |
| --- | --- |
| Parser/routing | Help nhận backend mới. Native chạy với adapter env unset và không chạm adapter sentinel cấu hình trong test; lỗi native không vào ACP. `claude`/`codex` vẫn vào nhánh cũ, kể cả khi có biến native. |
| Preflight | Thiếu/sai key, model ngoài allowlist, endpoint bị cấm, và integrated không có binding/readiness đều bị chặn; kiểm tra không gửi HTTP, không hạ quyền sang text-only, không lộ sentinel trong diagnostic. |
| Integrated | Fake provider gọi tool tìm/đọc đúng project, có `file_read` range và nhận result đúng tool ID; stream text tới terminal hợp lệ. Catalog chỉ của `forgerust`, không có `edit_commit`. Staged profile cho thấy overlay readback trong phiên và disk không đổi khi CLI kết thúc. |
| Lifecycle | Test cancel với synchronization (không dựa vào sleep), timeout hoặc lỗi output tại boundary mới; xác nhận status CLI, kết thúc stream và không ghi disk. Có case cleanup `Unconfirmed` → không exit thành công; không lặp lại ma trận lock MariaDB N4 nếu không đụng cleanup. |

Ưu tiên chạy test mục đang viết bằng filter tên ca; chạy các lệnh sau trên diff chốt. Target `agent_native_cli` là target **sẽ được thêm ở N5**:

```bash
cargo fmt --all && cargo fmt --all --check
cargo check --bin forgerust
cargo test --test agent_native_cli native_n5_ -- --test-threads=1
git diff --check
```

Nếu thêm unit test, chạy `cargo test --lib native_n5_ -- --test-threads=1`. Nếu diff chạm semantics parser/dispatch dùng chung, chọn test ACP offline theo đúng symbol bị ảnh hưởng trong `agent_acp` hoặc `agent_claude_contract`; tra tên test trước khi chạy. Nếu sửa boundary transport/bridge/cleanup, chỉ chạy thêm test tương ứng (ví dụ `production_policy_and_redaction` hoặc `native_n4_cancel_inflight_mcp_cleanup`), ghi lý do. Xác nhận filter thực sự chạy test; **0 test hoặc ignored không tính PASS**. Dùng lại Cargo cache và incremental: không `cargo clean`, không `CARGO_INCREMENTAL=0`, không `cargo test` toàn bộ hoặc `--all-targets` mặc định. Quy tắc kiểm tra hẹp này áp dụng riêng cho N5, thay cho lượt full trong kế hoạch tổng.

## 4. Điều kiện bàn giao N6

- Route native độc lập, config/project fail closed, ACP cũ không đổi; test hẹp chứng minh CLI → fake provider → ForgeRust tools → output/cleanup.
- Không có direct write, auto-commit, external discovery hay credential leak; `Unconfirmed` không được báo là thành công. Không claim cancellation cho mọi domain operation.
- Ghi `docs/native-agent/phase-N5/revision-1-rp.md`: file/symbol đã đổi, CLI/config thực tế, lệnh test và số pass/fail/ignored, boundary chưa chứng minh và lý do. Điều hướng Rust bằng `code_search` → `code_read` kèm checksum, kiểm tra lại sau khi index cập nhật; fallback đọc trực tiếp chỉ cho tài liệu hoặc trường hợp được phép, ghi rõ giới hạn.
- Ghi riêng live Anthropic, remote CI và commit/push là **NOT RUN** nếu chưa có ủy quyền. N6 mới chạy API thật với consent, budget, credential và project fixture được phép gửi dữ liệu; N7 mới dùng remote evidence theo exact source SHA. N5 PASS local không thay thế acceptance hai phase đó.
