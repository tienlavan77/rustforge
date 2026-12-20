# Agent profile — Review code và hướng dẫn sửa R1

**Trạng thái:** `PARTIAL — CRUD đã có, API gọi agent chưa đủ điều kiện`. Tài liệu này review phần triển khai được ghi trong `docs/native-agent/agent-profile-rp.md` và đưa hướng dẫn sửa cho coder. Chưa sửa Rust trong revision này.

## 1. Bằng chứng đã review

Đã kiểm tra các symbol hiện có bằng quy trình `code_search -> code_read`:

- `src/modules/agent_profiles/handler.rs::routes`: đã đăng ký Admin-only CRUD:
  - `POST/GET /api/admin/agents`
  - `GET/PUT/DELETE /api/admin/agents/{id}`
- `src/modules/agent_profiles/service.rs::AgentProfileService`: đã validate input, gọi repository, map lỗi database và áp dụng version guard.
- `src/modules/agent_profiles/repository.rs::AgentProfileRepository`: đã có create/list/find/update/delete; update dùng `WHERE id = ? AND version = ?` và tăng `version` nguyên tử.
- `src/modules/agent_profiles/model.rs`: profile có `gateway`, `model`, `effort`, `secret_ref`, `enabled`, `version` và timestamps.

Báo cáo R0 cho biết đã pass `cargo fmt --all --check`, `cargo check --bin forgerust-server`, targeted AppError tests và `git diff --check`. Tuy nhiên chưa có migration up/down/up trên database disposable, chưa có integration CRUD tests, chưa có pagination thật, chưa có `/invoke`, acceptance-runs hoặc provider transport test.

## 2. Findings cần sửa trước khi gọi agent

### F1 — Chưa có API gọi agent

R0 mới triển khai CRUD; chưa có `POST /api/admin/agents/{id}/invoke`. Không được báo agent profile đã chạy được chỉ vì CRUD pass.

**Sửa:** thêm một module/entrypoint invoke riêng, tái sử dụng native runner/provider transport hiện có. HTTP handler chỉ làm authentication, input validation, profile snapshot và admission; không tạo agent loop thứ hai trong handler.

### F2 — Chưa xác định contract `message` và token đúng ranh giới

`message` phải là input của user gửi cho agent; token Admin chỉ xác thực caller với ForgeRust. Không được đưa Bearer token vào Anthropic/gateway. API key gateway phải resolve từ `secret_ref` phía server và chỉ gửi tới gateway đã bind.

**Sửa:** contract tối thiểu:

```http
POST /api/admin/agents/{id}/invoke
Authorization: Bearer <FORGERUST_ADMIN_TOKEN>
Content-Type: application/json

{"message":"..."}
```

- Body chỉ nhận `message`; không nhận `api_key`, `token`, URL, `model`, `gateway`, tool list, `project_id`, filesystem path hoặc prompt history.
- `message` phải là UTF-8, không rỗng sau trim, có giới hạn byte được kiểm tra trước khi vào runner.
- Bearer token không được log, lưu database, truyền provider hoặc đưa vào prompt.
- Response chỉ trả `invocation_id`/kết quả đã lọc; không trả secret, raw headers, raw provider payload hoặc raw tool input.
- Nếu API dùng token provider riêng, đó là secret store reference và không được gọi nhầm là Admin token.

### F3 — `secret_ref` đang có nguy cơ bị trả ra CRUD response

`AgentProfile` derive `Serialize` và có field `secret_ref`. Dù đây không phải API key, việc trả tham chiếu secret cho client là không cần thiết và có thể làm lộ tên secret store hoặc giúp dò cấu hình.

**Sửa:** tách DTO:

- `AgentProfileRecord`: dùng nội bộ repository/service.
- `AgentProfileResponse`: chỉ trả `id`, `name`, `enabled`, `gateway`, `model`, `effort`, `version`, timestamps; không có `secret_ref`.
- `AgentProfileWrite`/input nhận `secret_ref` nếu Admin được phép cấu hình, nhưng response chỉ trả trạng thái đã cấu hình hoặc không trả field này.
- Không log `secret_ref`; không resolve secret trong CRUD.

### F4 — Validation hiện tại mới kiểm tra hình thức, chưa kiểm tra registry

`service::validate` chỉ kiểm tra rỗng, độ dài, `://` và `=`. Điều này chưa chứng minh `gateway`, `model`, `effort` hợp lệ hoặc `secret_ref` được bind đúng gateway.

**Sửa:** thêm server-side `GatewayRegistry`/configuration boundary:

1. `gateway` phải là key tồn tại trong allowlist deployment.
2. Registry trả endpoint và protocol cố định; client không cung cấp URL.
3. `model` phải nằm trong model allowlist của gateway.
4. `effort` phải được model/gateway hỗ trợ; `NULL` nghĩa là không gửi.
5. `secret_ref` phải tồn tại trong secret store và có scope đúng gateway; chỉ kiểm tra metadata/ownership, không đưa secret vào response.
6. CRUD không gọi provider và không gửi probe request.

Nếu registry/secret store chưa có interface production, coder phải tạo trait seam và test double test-only; không mặc định coi một chuỗi bất kỳ là cấu hình hợp lệ.

### F5 — List chưa phân trang thật

Handler gọi `list()` và trả toàn bộ bảng, trong khi kế hoạch yêu cầu phân trang và giới hạn tối đa. `AgentProfileList.total = items.len()` chỉ là số lượng trang hiện tại, không phải total database nếu sau này có paging.

**Sửa:** thêm `page`/`limit` hoặc cursor theo quy ước API hiện có; áp giới hạn server bất kể client gửi giá trị nào. Repository dùng `LIMIT/OFFSET` hoặc cursor bind parameter, thứ tự ổn định. Response phải phân biệt `items`, `page/limit` và `total` nếu count được hỗ trợ. Không tải vô hạn số profile vào memory.

### F6 — `PUT` toàn phần và version guard cần test cạnh tranh

SQL update đã có điều kiện `id + version`, nhưng service sau khi update `0 rows` thực hiện thêm `find_by_id`; đây là phân loại lỗi sau cạnh tranh và cần integration test chứng minh không ghi đè bản mới. Cũng cần xác định rõ `updated_at` có được DB tự cập nhật hay câu UPDATE phải set explicit.

**Sửa/test:**

- Hai update cùng version: đúng một request `200`, request còn lại `409`.
- Update profile không tồn tại: `404`.
- Unique name race: một request thành công, request kia `409`.
- `version` không overflow/giảm; reject version không hợp lệ.
- `updated_at` thay đổi cùng update và không thay đổi khi update thất bại.
- Read-back dùng DTO đã lọc, không lộ `secret_ref` nếu không cần.

### F7 — Xóa profile và run đang chạy chưa có lifecycle rule được thực thi

Kế hoạch nói delete/disable chặn run mới nhưng không hủy run đang chạy. Hiện CRUD chưa có invoke nên chưa có admission registry để bảo đảm điều này.

**Sửa:** khi invoke bắt đầu, snapshot toàn bộ profile (`id/version/gateway/model/effort/secret_ref`) vào invocation context; không đọc lại profile giữa các request continuation. Disable/delete chỉ chặn admission mới. Không cascade delete `.forgerust/tmp`, không xóa evidence của invocation đang chạy. Nếu cần hủy, phải có operation cancellation riêng với quyền và receipt rõ ràng.

## 3. Hướng dẫn triển khai `POST /invoke`

### 3.1 Route và authentication

- Đặt route dưới namespace Admin hiện có, dùng cùng `authenticate_with_app_state` và `require_role`.
- Không mở route public hoặc cho role thường gọi bằng cách bỏ middleware.
- Kiểm tra body size trước khi deserialize nếu framework hỗ trợ; sau deserialize vẫn kiểm tra byte length.
- Dùng request correlation/invocation ID do server tạo; không nhận ID tùy ý làm đường dẫn runtime.

### 3.2 Admission và profile snapshot

Thứ tự fail-closed:

1. Authenticate Admin.
2. Validate `message`.
3. Load profile; yêu cầu tồn tại và `enabled=true`.
4. Snapshot profile/version.
5. Resolve `gateway` trong registry.
6. Validate model/effort và protocol.
7. Resolve `secret_ref` qua secret store với scope gateway.
8. Kiểm tra live policy/quota ở boundary server.
9. Tạo owner cho invocation, workspace dưới `.forgerust/tmp/native-invoke/<invocation_id>/` và cleanup guard.
10. Chỉ sau đó mới admit provider request.

Nếu bất kỳ bước nào thất bại: trả lỗi đã lọc, không gọi provider, không tạo fake success.

### 3.3 Claude protocol N6

- N6 chỉ dùng Claude native qua Anthropic Messages `POST /v1/messages`.
- Dùng `model` và `effort` từ snapshot; không cho client override.
- Không thêm `/v1/responses`, không dùng ACP fallback, không tự động retry.
- Nếu `gateway` trỏ tới Codex/Responses trong tương lai, đó phải là runtime/adapter riêng; không suy ra protocol từ tên gateway và không đưa vào N6.
- Kiểm tra response stop/error, SSE framing và tool-use theo decoder native hiện có; không coi HTTP `200` là agent thành công.

### 3.4 Token và secret

- `Authorization: Bearer` chỉ dành cho ForgeRust Admin middleware.
- API key provider lấy qua `secret_ref` ở server; dùng header transport nội bộ, redacted khỏi error/log.
- Không lưu token/key trong DB, `.forgerust/tmp`, report, trace, event, prompt hoặc response.
- Không echo toàn bộ request headers khi lỗi upstream.
- Test bằng secret giả lập phải kiểm tra key chỉ xuất hiện ở test transport đúng gateway, không xuất hiện ở log/response.

### 3.5 Kết quả và cleanup

- Thành công chỉ sau khi runner có terminal evidence hợp lệ và cleanup hoàn tất theo contract.
- Timeout/client disconnect: revoke trước drain, await owner cleanup; không coi disconnect là provider cancellation thành công.
- Overlay phải discard/close; không tự commit. File access vẫn qua FileService/project-session binding.
- Có thể lưu report đã redact trong `.forgerust/tmp`, nhưng không lưu runtime vào database.

## 4. Test bắt buộc trước revision tiếp theo

### CRUD

- Migration disposable DB: up → insert/read → down → up.
- Admin: `401`, `403`, `201`, list, get, update, delete.
- Duplicate name `409`; not found `404`; invalid JSON/field `400`.
- Response không chứa API key hoặc `secret_ref` ngoài policy rõ ràng.
- Pagination giới hạn bộ nhớ.
- Concurrent update cùng version chỉ một request thành công.
- Spy provider/transport chứng minh mọi CRUD path có provider request count bằng `0`.

### Invoke

- Admin token hợp lệ mới được gọi; token không đi tới gateway.
- Profile disabled/missing, gateway/model/effort/secret scope sai đều fail trước provider request.
- Message rỗng/quá lớn/invalid JSON bị từ chối.
- Profile snapshot không đổi khi Admin update/delete sau admission.
- API key chỉ được gửi tới endpoint của gateway registry; redirect/URL client tùy ý bị từ chối.
- Test transport chứng minh message, model và effort đúng; không dùng test transport làm live evidence.
- Timeout, disconnect, SSE framing error, tool error và provider error đều cleanup; không retry tự động.
- Không có raw prompt, token, header, response payload hoặc tool payload trong log/report.

### Không làm trong R1

- Không chạy provider live.
- Không triển khai Codex/Responses.
- Không thêm bảng runtime.
- Không thêm cost/max fields vào `agents`.
- Không tạo API nhận prompt tùy ý rồi bypass project/session/FileService boundary.
- Không tự động approve live chỉ vì Admin CRUD thành công.

## 5. Trạng thái sau review

- **Đã có:** migration và vertical slice CRUD Admin, version guard cơ bản, validation hình thức, no-provider CRUD intent.
- **Cần sửa/hoàn thiện:** DTO redaction, registry validation, phân trang, integration/concurrency tests, migration disposable validation.
- **Chưa có:** `POST /api/admin/agents/{id}/invoke`, message/token contract trong code, secret resolution boundary, native runner integration, timeout/cancellation/cleanup tests, acceptance-runs API.
- **N6:** vẫn `PARTIAL`; chưa có live provider evidence. Chỉ chuyển trạng thái sau khi các evidence tương ứng được thu thập theo R19.

## 6. Lệnh validation đề xuất cho coder

Chỉ chạy targeted validation liên quan thay đổi:

```text
cargo fmt --all --check
cargo check --bin forgerust-server
cargo test --test <agent-profile-crud-test> -- --test-threads=1
cargo test --test <agent-invoke-offline-test> -- --test-threads=1
cargo test --lib <changed_module_tests> -- --test-threads=1
git diff --check
```

Báo cáo phải tách rõ `PASS`, `FAIL`, `IGNORED`; không gọi full suite, Remote CI hoặc provider live mặc định. Nếu chưa có test target tương ứng, ghi `NOT RUN`, không dùng `cargo check` để thay thế integration evidence.
