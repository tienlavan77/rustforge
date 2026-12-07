# MCP `code_search` Registration — Repair Plan R3

> Ngày: 2026-12-07  
> Input: [`report-register.md`](report-register.md)  
> Previous handoff: [`rp-register-r2.md`](rp-register-r2.md)  
> Lỗi mới quan sát được ở CLI: `MCP CLI command failed: mutation_id_conflict`  
> Yêu cầu sản phẩm bổ sung từ user: **`code_search` là default built-in tool cho mọi dự án** — khi cài/chạy MCP cho bất kỳ dự án nào là dùng được luôn, không phải chạy `mcp project tools add` từng dự án.  
> Status: **R3 HANDOFF — sửa contract CLI (`reason_code` / `mutation_id_conflict`) và bật `code_search` thành default project-scoped tool cho mọi dự án**

## 1. Phân tích nguyên nhân `MCP CLI command failed: mutation_id_conflict`

Trong `src/modules/mcp/persistence.rs` (`mutate`), khi `mutation_id` đã tồn tại trong bảng `mcp_registry_revisions`:

```rust
if previous.as_deref() == Some(&hash) {
    // replay hợp lệ -> trả lại receipt cũ
} else {
    Err(McpAdminError::Conflict("mutation_id_conflict"))
}
```

Trong đó `hash = mutation_hash(actor, name, version, operation, &request)` bind 6 trường:
`[actor, name, version, operation, expected_revision, reason_code]`.

Lỗi `mutation_id_conflict` xảy ra trong hai tình huống khác nhau:

1. **Đúng contract (tái sử dụng `mutation_id` cho một thao tác khác):**
   - Ví dụ: sau `register` nhận về `mutation_id = 14dea24c-...`, người dùng copy lại đúng `mutation_id` đó để chạy `publish` hoặc `enable`, hoặc dùng cùng một UUID cho hai lần gọi khác `operation` / `expected_revision` / `name` / `version`.
   - Hành vi **bắt buộc giữ nguyên**: từ chối với `mutation_id_conflict`, **không** được ghi đè hoặc bỏ qua kiểm tra idempotency.
2. **Bug ẩn trong local CLI (`reason_code` bị bỏ qua):**
   - `McpMutationArgs` trong `src/cli/command.rs` khai báo `--reason-code` với default `"maintenance"` và cho phép `maintenance | release | validation`.
   - Nhưng `src/cli/commands/mcp.rs` không truyền `args.mutation.reason_code` vào `local_mutate()`, còn `persistence::local_mutate()` đang **hard-code `reason_code: Reason::Release`**.
   - Hệ quả:
     - Lệnh CLI có `--reason-code maintenance` (hoặc default không truyền `--reason-code`) bị ghi thành `release` vào audit/hash.
     - Nếu một mutation được tạo với `maintenance` (qua HTTP/path khác) rồi replay bằng CLI (hoặc ngược lại) với cùng `mutation_id`, `payload_hash` bị lệch dù input giống nhau → `mutation_id_conflict` sai.
3. **Thiếu hướng dẫn hành động ở CLI & ergonomics cho local operator:**
   - Hiện CLI chỉ in đúng một dòng `MCP CLI command failed: mutation_id_conflict`, không giải thích rằng mỗi bước lifecycle (`register` / `publish` / `enable` / `disable`) cần một UUID mới, hoặc `mutation_id` chỉ được dùng lại khi replay **nguyên xi** cùng lệnh và tham số.
   - Đồng thời `McpMutationArgs` đang bắt buộc người dùng phải tự sinh `--mutation-id <UUID>` bằng tay ở mọi lệnh local `publish` / `enable` / `disable`, rất dễ khiến người dùng copy nhầm `mutation_id` từ receipt của bước trước.

## 2. Việc coder cần sửa trong R3

### 2.1. Sửa bug `reason_code` trong `local_mutate` (Bắt buộc)

- Parse `args.mutation.reason_code` thành `Reason` (`maintenance` / `release` / `validation`) trong `local_mutate()` thay vì hard-code `Reason::Release`:
  - `src/cli/commands/mcp.rs`: truyền `&args.mutation.reason_code` vào `persistence::local_mutate(...)` cho cả `Publish`, `Enable`, `Disable`.
  - `src/modules/mcp/persistence.rs`: nhận `reason_code: &str` và parse bằng `Reason::parse(reason_code).ok_or(McpAdminError::Conflict("invalid_reason_code"))` (hoặc map sang `AppError::BadRequest` ở CLI boundary nếu không hợp lệ).
- Đảm bảo `mutation_hash(...)` và `audit::append(...)` dùng đúng `reason_code` mà CLI truyền vào.

### 2.2. Giữ chặt contract `mutation_id_conflict`, cải thiện ergonomics ở local CLI

- **Tuyệt đối không** nới lỏng kiểm tra `mutation_id` hay `payload_hash` trong `mutate()`. Nếu `mutation_id` đã tồn tại với payload khác (khác operation, name, version, expected_revision hoặc reason_code), vẫn phải trả `mutation_id_conflict`.
- **Cải thiện `--mutation-id` cho local CLI (khuyến nghị rõ ràng, giữ tương thích ngược):**
  - Cho phép `--mutation-id` là `Option<Uuid>` trên local transition commands (hoặc giữ required ở `mcp admin ...` nếu remote admin test yêu cầu).
  - Nếu người dùng truyền `--mutation-id <UUID>`: dùng đúng UUID đó để hỗ trợ idempotent retry/replay.
  - Nếu người dùng **không** truyền `--mutation-id` ở lệnh local: tự sinh `Uuid::new_v4()` cho lần chạy mới, tránh việc operator phải copy UUID từ bước trước.
  - Nếu giữ `--mutation-id` bắt buộc theo contract hiện tại, phải cập nhật `help` của clap để ghi rõ: *phải là UUID mới cho mỗi bước, chỉ tái sử dụng khi retry đúng cùng lệnh*.
- **Cải thiện thông báo lỗi ở CLI boundary (`map_local_mcp_error` trong `src/cli/commands/mcp.rs`):**
  - Vẫn dùng `crate::shared::error::AppError::Conflict(...)`, **không** tạo error enum mới.
  - Giữ nguyên mã máy `mutation_id_conflict` trong chuỗi lỗi (để không phá bất kỳ test nào đang assert `.contains("mutation_id_conflict")`), kèm gợi ý ngắn, an toàn, không lộ dữ liệu nhạy cảm:
    ```text
    mutation_id_conflict: mutation_id was already used for a different operation or revision; pass a new UUID for each lifecycle step, or retry with the exact same arguments
    ```
  - Tương tự với `registry_revision_conflict`: giữ nguyên token `registry_revision_conflict` và gợi ý kiểm tra lại revision hiện tại.
  - **Không** thay đổi response HTTP của `McpAdminError` (biên HTTP vẫn chỉ trả `{"error":"mutation_id_conflict"}`).

### 2.3. Kiểm tra lại `mcp tools list` để hỗ trợ lấy `revision` hiện tại

- Hiện người dùng chạy `register-builtin` thấy `"revision": 3`, nhưng nếu họ quên revision hiện tại trước khi chạy `publish` / `enable`, `mcp tools list` hiện không in registry revision.
- Bổ sung `revision` vào output của `mcp tools list` (cả JSON `"revision": <u64>` lẫn text, không làm vỡ format hiện có nếu có test đang parse text/JSON — kiểm tra trước tất cả test liên quan `mcp tools list`).

### 2.4. Bật `code_search` thành default built-in tool cho mọi dự án (Yêu cầu mới từ user)

Yêu cầu sản phẩm: khi cài/chạy MCP cho bất kỳ dự án nào (`forgerust mcp-server --project-id <id>` hoặc cài MCP client cho dự án), `code_search` phải **có sẵn để dùng luôn**, không bắt người dùng phải chạy `mcp project tools add` cho từng dự án.

Thiết kế bắt buộc để vẫn giữ nguyên bảo mật và cách ly giữa các dự án:

1. **Seed mặc định trong `persistence::initialize()` (`src/modules/mcp/persistence.rs`):**
   - Bỏ bộ lọc `.filter(|item| item.name != "code_search")` khi seed mặc định ở `initialize()` để DB mới có sẵn `code_search@1` ở trạng thái `enabled` ngay từ đầu (giống các default built-in tools khác).
   - **Chỉ** seed policy `scope = 'project'`, `project_id = NULL`, `principal_role = 'admin'`, `capability = 'CodeSearch'`, `effect = 'allow'` (wildcard cho mọi dự án đã bind `project_id`).
   - **Không** seed `scope = 'global'` cho `code_search`, để phiên stdio **không có `project_id`** vẫn không thấy và không gọi được `code_search`.
2. **Trường hợp DB đã tồn tại (đã qua `revision > 1`):**
   - Khi `code_search` được `register-builtin` → `publish` → `enable` (như DB hiện tại của user): trong nhánh `Register` của `mutate()` (`src/modules/mcp/persistence.rs`), seed sẵn 1 policy `scope = 'project'`, `project_id = NULL`, `principal_role = 'admin'`, `capability = 'CodeSearch'`, `effect = 'allow'` (không seed `scope = 'global'`).
   - Nếu DB đã lỡ register `code_search` trước R3 mà chưa có wildcard project policy: khi chạy `enable` (hoặc qua migration/idempotent check trong `local_mutate` khi enable `code_search`), đảm bảo policy `scope = 'project', project_id IS NULL, capability = 'CodeSearch', effect = 'allow'` tồn tại nếu chưa có row `deny` tường minh.
3. **Sửa `persistence::stdio_visible_names()` (`src/modules/mcp/persistence.rs`):**
   - Hiện tại nhánh `if let Some(project_id) = project_id` chỉ query `p.project_id = ?`, nên không khớp policy wildcard `p.project_id IS NULL`.
   - Cập nhật để đồng bộ với `policy::allowed`: một tool `enabled` được hiển thị cho `Some(project_id)` nếu:
     - có policy `scope = 'project'`, `(p.project_id = ? OR p.project_id IS NULL)`, `principal_role = 'admin'`, `status = 'active'`, `effect = 'allow'`, **và**
     - **không** có policy `effect = 'deny'` cho `(p.project_id = ? OR p.project_id IS NULL)` (vẫn hỗ trợ tắt riêng cho 1 dự án nếu cần sau này).
   - Lưu ý **không làm vỡ test cách ly `skills_discover`** trong `tests/mcp_cli_tools_agent_spawn.rs` (test đó xóa global policy `SkillSearch` rồi chỉ add `skills_discover` cho project A để kiểm tra A thấy / B không thấy; kiểm tra xem `initialize()` hiện có tạo `scope='project', project_id=NULL` cho `skills_*` không — nếu có thì cần đảm bảo test `mcp_cli_tools_agent_spawn` không bị regression).
4. **Giữ nguyên các rào chắn an toàn:**
   - Cách ly dữ liệu dự án A/B vẫn được enforce cứng bởi `session.project_id` + `admit_tool` (từ chối `arguments.project_id` với `project_context_mismatch`) + `code_search::search` bind `project_id`.
   - `code_search` tiếp tục **ngoài phạm vi HTTP transport** (không xuất hiện ở HTTP `tools/list`).

### 2.5. Đồng bộ tài liệu `report-register.md`

- Hiện `report-register.md` còn lẫn các đoạn lịch sử R1 ở phần trên ("Việc còn lại" vẫn ghi chưa có test subprocess dù phần R2 bên dưới đã ghi COMPLETE).
- Đánh dấu rõ phần trên là historical/R1 và tách rõ mục R3 sau khi hoàn tất thay đổi + test.

## 3. Tests bắt buộc cho R3

Thêm/cập nhật trong `tests/mcp_cli_tools_local_mutation.rs` (trên `Fixture::isolated()`):

1. **`reason_code` propagation & replay:**
   - Gọi `publish` với `--reason-code maintenance` và `--mutation-id <id1>` → thành công; kiểm tra row mới nhất trong `mcp_audit_events` có `reason_code = 'maintenance'`.
   - Replay lại đúng lệnh `publish` với `--reason-code maintenance` và cùng `--mutation-id <id1>` → thành công, trả lại đúng receipt cũ, revision không tăng.
   - Gọi lại cùng `--mutation-id <id1>` nhưng đổi `--reason-code release` → fail với `mutation_id_conflict`.
2. **Tái sử dụng `mutation_id` của `register` sang `publish`:**
   - Lấy `mutation_id` từ output của `register-builtin` rồi truyền vào `publish` → fail với `mutation_id_conflict`, revision và status không đổi, stderr vẫn có `mutation_id_conflict` kèm hướng dẫn ngắn và không chứa `DATABASE_URL` / `AUTH_JWT_SECRET`.
3. **Auto-generated `mutation_id` (nếu chọn làm `--mutation-id` optional cho local CLI):**
   - Chạy `publish` và `enable` không truyền `--mutation-id` → cả hai thành công, mỗi bước sinh một UUID khác nhau, revision tăng đều, audit chain hợp lệ sau restart.
4. **Default built-in `code_search` dùng được luôn cho mọi dự án không cần `project tools add`:**
   - Trên DB mới (`initialize()`), tạo project A và project B, **không** gọi `mcp project tools add`:
     - `mcp-server --project-id <A>`: `tools/list` có sẵn `code_search`; `tools/call code_search` trả đúng symbol của A, không trả symbol của B.
     - `mcp-server --project-id <B>`: `tools/list` có sẵn `code_search`; `tools/call code_search` trả đúng symbol của B, không trả symbol của A.
     - `mcp-server` không có `--project-id` (global session): `tools/list` **không** có `code_search`.
     - Truyền `arguments.project_id` vẫn bị reject với `project_context_mismatch`.
5. **Không phá HTTP admin contract và skill exposure isolation:**
   - Chạy lại toàn bộ targeted MCP tests (`mcp_cli_tools_agent_spawn`, `mcp_http_compat`, `mcp_http`, `mcp_stdio`, `mcp_reconciliation`, `mcp_audit_retention`) để chắc chắn không regression, HTTP response vẫn redacted và `code_search` vẫn không lộ sang HTTP.

## 4. Validation commands bắt buộc

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_reconciliation --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_http_compat --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_http --no-fail-fast -- --nocapture --test-threads=1
cargo test --test mcp_audit_retention --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

## 5. Definition of Done R3

```text
1. local_mutate() dùng đúng --reason-code từ CLI (không còn hard-code Reason::Release).
2. Replay cùng mutation_id + cùng payload (kể cả reason_code) trả receipt cũ; đổi payload trả mutation_id_conflict.
3. Tái sử dụng mutation_id từ bước register sang publish/enable vẫn bị reject với mutation_id_conflict.
4. Thông báo lỗi CLI giữ mã mutation_id_conflict / registry_revision_conflict qua AppError và có hướng dẫn hành động ngắn, không lộ secret.
5. Nếu mở optional --mutation-id cho local CLI, có test chứng minh auto-UUID hoạt động và không ảnh hưởng admin HTTP.
6. code_search là default built-in tool: bất kỳ dự án nào bind project_id trên stdio đều thấy và gọi được luôn không cần `mcp project tools add`, trong khi global session không thấy và dữ liệu A/B vẫn cách ly hoàn toàn.
7. HTTP contract và skill exposure isolation không regression; code_search vẫn chỉ nằm trong phạm vi stdio project-scoped.
8. Toàn bộ validation commands ở mục 4 pass và report-register.md được cập nhật trung thực (không claim full all-targets PASS / remote CI / SLO nếu chưa chạy).
```
