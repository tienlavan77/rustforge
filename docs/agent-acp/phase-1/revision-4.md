# Agent ACP — Phase 1, Revision 4: Chốt boundary FileService và profile text-only

> Đầu vào: `report.md` đến Revision 3 và `revision-3.md`. Trạng thái đầu vào: **PARTIAL**. Tài liệu này điều chỉnh phạm vi sandbox; không tự triển khai sandbox OS tổng quát, không tự mở live adapter.

## 1. Trả lời trực tiếp về FileService

**Đúng một phần.** FileService bảo đảm các thao tác project-relative của ForgeRust: root confinement, no-follow/path policy, checksum và transaction. Khi agent chỉ gọi các tool ForgeRust đã bind project (`file_read`, `code_read`, `code_search`, `code_grep`, sau này EditWorkspace), mọi đọc/ghi qua các tool đó đi qua boundary này.

Nhưng FileService **không kiểm soát trực tiếp process ACP**. Adapter là tiến trình ngoài; nếu nó có built-in shell, filesystem, terminal, hooks, plugins hoặc tool riêng, nó có thể thực hiện thao tác không đi qua FileService. `cwd` scratch, `env_clear`, `mcpServers=[]` và việc không truyền project root làm giảm phạm vi nhưng không chứng minh adapter không đọc/ghi ngoài scratch. Vì vậy không được dùng FileService để claim sandbox cho adapter.

## 2. Quyết định phạm vi Revision 4

Không triển khai OS sandbox tổng quát trong Revision 4 nếu mục tiêu chỉ là **text-only direct ACP**:

```text
ForgeRust → ACP adapter → nhận text
```

Profile này phải không cấp MCP, project root, EditWorkspace, filesystem/shell/terminal tool hoặc permission approval cho adapter. FileService không cần được dùng để sandbox adapter; nó chỉ bảo vệ các tool ForgeRust khi Phase 2 nối MCP.

Nếu adapter không thể cưỡng chế text-only và có quyền công cụ mặc định, giữ profile `live` ở **BLOCKED**, không chạy trên project thật và không dùng env marker/cwd tạm để thay thế isolation. Khi cần agent thao tác code hoặc tool ngoài text-only, phải mở workstream isolation riêng; không lẫn vào Definition of Done Phase 1.

## 3. P0 — Implement/check profile text-only

1. Giữ `DirectProfile`/fail-closed guard đã có: backend allowlist, executable absolute do operator cấu hình, version check bounded và profile evidence. Không thêm cờ bypass, không nhận executable/endpoint/key từ prompt.
2. Trước spawn, tạo một scratch rỗng qua helper hiện có chỉ để tránh gửi source/config hiện tại vào adapter. Scratch **không được mô tả là sandbox**. Truyền `mcpServers=[]`, không truyền project ID/root, không truyền tool list và không tự approve permission.
3. Qua capability/profile của từng adapter, xác minh có thật sự tắt built-in shell/filesystem/terminal, hooks/plugins và config kế thừa hay không. Nếu không có contract cưỡng chế, trả `profile_unavailable` trước khi gửi prompt. Không cần dựng cgroup/subreaper cho profile text-only nếu không claim agent đã bị sandbox; nhưng vẫn phải thu hồi child process mà ForgeRust đã spawn.
4. Giữ env allowlist tối thiểu và credential handling riêng theo adapter. Không đưa provider key vào prompt, argv, log, MCP child hoặc source. Không chạy live nếu auth profile chưa được operator duyệt.

## 4. P1 — Củng cố transport và cleanup

- Giữ ACP protocol 1, session/request identity, bounded frame/prompt, control filtering, flush delta và chỉ `end_turn` là success.
- Giữ `session/cancel` khi contract hỗ trợ; sau grace period bounded, kill/reap process group thuộc run. Ghi riêng `cancel_requested`, `adapter_cancelled` nếu có evidence và `cleanup_completed`; không gọi cleanup evidence là adapter cancel acknowledgement.
- Test EOF, malformed/oversized/no-newline frame, sai session/request ID, timeout, adapter không phản hồi cancel, stderr không lọt vào stdout và control sequence không điều khiển terminal.
- Không tự retry prompt, không gửi source/diff/secret và không ghi raw transcript. FileService không thay thế process cleanup.

## 5. P1 — Kiểm thử direct text-only

### Offline/fake adapter

- Có ít nhất hai text delta trước final response.
- `end_turn` mới là success; cancelled/timeout/EOF/protocol error là trạng thái riêng.
- Kiểm tra scratch rỗng, `mcpServers=[]`, không có project binding, không có permission được auto-approve.
- Kiểm tra process child do launcher tạo được kill/reap ở success/error/timeout/cancel và scratch cleanup.

### Live Codex và Claude

Chỉ chạy sau khi operator cung cấp executable/version/auth profile hợp lệ và đồng ý prompt mẫu không nhạy cảm, có thể phát sinh chi phí. Chạy trong scratch, không truyền source. Với mỗi backend ghi version, protocol milestones, text delta, final status, cancel/cleanup và exit code. Claude phải đạt minimum version của adapter tham khảo; nếu không, giữ `unsupported_version`/`BLOCKED`.

Nếu adapter không cho phép text-only profile hoặc chưa có capability evidence, **không chạy live**. Đây là kết quả đúng, không phải lý do để triển khai sandbox vội vàng.

## 6. Validation và Definition of Done

Sau source cuối chạy tuần tự:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Báo cáo tách mock/offline, Codex live, Claude live, blocked/unsupported, cleanup và remote CI. Không ghi secret, raw prompt/transcript, absolute secret path hoặc stderr thô.

Phase 1 chỉ được chuyển khỏi **PARTIAL** khi cả hai backend direct đạt text stream, completion, cancellation/cleanup theo contract và profile text-only được xác minh. Nếu chưa đạt auth, version hoặc capability profile, giữ `BLOCKED` chính xác. FileService/project binding/MCP, renderer, gateway và EditWorkspace vẫn để Phase sau.
