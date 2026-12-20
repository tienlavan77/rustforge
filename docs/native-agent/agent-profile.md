# Agent profile — Migration, CRUD và API gọi agent

**Trạng thái:** Kế hoạch giao coder, chưa triển khai. Làm migration và CRUD trước; sau đó nối API gọi agent và API nghiệm thu N6. Tiêu chí live chi tiết: [N6 R19](phase-N6/revision-19.md).

## 1. Migration database cho bảng `agents`

Tạo cặp migration `migrations/<timestamp>_create_agents.up.sql` và `migrations/<timestamp>_create_agents.down.sql`. Chọn timestamp chưa dùng và theo quy ước migration, khóa chính và timestamp hiện có của ForgeRust.

| Cột | Kiểu/giá trị đề xuất | Ràng buộc |
| --- | --- | --- |
| `id` | Kiểu khóa chính theo repo | Primary key do server/DB cấp |
| `name` | `VARCHAR(100)` | `NOT NULL`, `UNIQUE`; trim, từ chối tên rỗng |
| `enabled` | `BOOLEAN DEFAULT FALSE` | `NOT NULL`; bật không tự khởi chạy |
| `gateway` | `VARCHAR(100)` | `NOT NULL`; tên gateway trong cấu hình server, không phải URL |
| `model` | `VARCHAR(128)` | `NOT NULL`; một model ID được gateway cho phép |
| `effort` | `VARCHAR(32)`, nullable | `NULL` nghĩa là không gửi effort; giá trị hợp lệ theo model |
| `secret_ref` | `VARCHAR(100)` | `NOT NULL`; tham chiếu API key trong secret store, không phải giá trị key |
| `version` | `BIGINT DEFAULT 1` | `NOT NULL`, `CHECK (version >= 1)`; tăng nguyên tử khi cập nhật |
| `created_at` | Timestamp theo repo | `NOT NULL`; thiết lập lúc tạo |
| `updated_at` | Timestamp theo repo | `NOT NULL`; cập nhật cùng `version` |

- **Up:** tạo bảng và ràng buộc; dùng unique constraint cho `name`, không tạo thêm index trùng chức năng. Không seed profile, không nhập API key từ file hay môi trường vào DB.
- **Down:** chỉ gỡ bảng do migration này tạo. Kiểm thử up → down → up trên DB thử nghiệm; rollback sẽ xóa profile nên không chạy thử trên DB đang dùng.
- **Không thêm** `route`, `endpoint_ref`, `max_*`, `run_timeout_seconds` hay cột ngân sách. Không tạo bảng `runs` và không lưu prompt, token, API key, transcript, tiến độ, usage hay kết quả chạy trong DB. `secret_ref` là định danh cấu hình, không phải secret.

## 2. CRUD Admin

Dùng middleware xác thực và kiểm tra role Admin hiện có cho toàn bộ route bên dưới. Bearer token thiếu hoặc không hợp lệ trả `401`; token đã xác thực nhưng không có quyền Admin trả `403`. CRUD không gửi request provider, kể cả để kiểm tra credential.

| API | Request và hành vi |
| --- | --- |
| `POST /api/admin/agents` | Nhận `name`, `gateway`, `model`, `effort`, `secret_ref` và tùy chọn `enabled`; tạo profile, trả `201` cùng profile và `version: 1` |
| `GET /api/admin/agents` | Trả danh sách theo thứ tự ổn định, phân trang theo quy ước API hiện có và có giới hạn tối đa |
| `GET /api/admin/agents/{id}` | Trả một profile hoặc `404` |
| `PUT /api/admin/agents/{id}` | Nhận toàn bộ trường chỉnh sửa và `version` client đã đọc. Update theo `id` + `version` trong một phép ghi; trả `200` cùng version mới, `409` nếu version cũ, `404` nếu không còn profile |
| `DELETE /api/admin/agents/{id}` | Xóa profile, trả `204` hoặc `404`; không xóa thư mục runtime hoặc báo cáo nghiệm thu |

- Kiểm tra tên, `gateway`/`model`/`effort`, và `secret_ref` có được phép dùng với gateway theo cấu hình server. Tên trùng trả `409`; JSON hoặc trường không hợp lệ trả `400`. Không nhận URL, API key thô, trường runtime hoặc trường do server cấp trong payload ghi.
- Response chỉ có metadata và các trường profile, kể cả `secret_ref` nếu cần chỉnh sửa; tuyệt đối không trả giá trị API key. Không resolve giá trị key chỉ để list/read/update profile.
- Sửa profile không thay đổi snapshot của lần gọi đã được nhận; disable/xóa chặn lần gọi mới, không mặc định hủy lần đang chạy. Giữ nguyên các route ACP hiện có.

## 3. API gọi agent bằng `message` và token Admin

### Hợp đồng HTTP

Đề xuất `POST /api/admin/agents/{id}/invoke`. Đây là API gọi agent với một message, **khác** API nghiệm thu bốn ca ở mục 4. Phiên bản đầu xử lý đồng bộ trong timeout server đã cấu hình và trả kết quả JSON; chưa làm streaming, hội thoại lưu DB hoặc job chạy nền cho endpoint này.

```http
POST /api/admin/agents/<agent_id>/invoke
Authorization: Bearer <FORGERUST_ADMIN_TOKEN>
Content-Type: application/json

{"message":"Đọc fixture mẫu và tóm tắt chức năng của nó."}
```

- **Hai credential khác nhau:** Bearer token xác thực Admin với ForgeRust và không chuyển ra gateway. API key của gateway được đọc phía server qua `secret_ref`, chỉ gửi tới gateway đã ràng buộc với credential đó, không nhận từ client.
- Body chỉ nhận `message`: chuỗi UTF-8 không rỗng sau khi kiểm tra whitespace, giới hạn byte trước và sau khi parse theo policy server. Không nhận `token`, lịch sử hội thoại, URL, tool list, model override, đường dẫn filesystem hay `project_id` trong body. Nếu về sau cần cấu hình token sinh output, đó là policy thực thi phía server, không phải Bearer token và không phải cột `agents`.
- Thành công trả `200`, ví dụ `{"invocation_id":"…","message":"Kết quả agent…"}`. Không trả raw response của provider, tool payload hoặc secret. Trả `400` cho body sai, `413` cho body quá lớn, `404` cho ID không tồn tại, `409` cho profile bị tắt, `429` khi chạm giới hạn nhận lượt, `503` khi thiếu cấu hình/secret hoặc chưa bật live, `502` cho lỗi upstream và `504` cho timeout. Thông báo lỗi chỉ chứa mã/lý do đã lọc.
- Một `POST` hợp lệ của Admin là lệnh chạy message đó trong phạm vi chính sách server đã bật; **không hỏi duyệt lại** trong cùng lượt. Không retry tự động ở client hoặc runner: timeout/lỗi mạng không chứng minh provider chưa xử lý. Không dùng API này để chạy lại hoặc xác nhận kết quả nghiệm thu.

### Luồng xử lý

1. **Xác thực và admission:** kiểm tra Admin, validate body, đọc profile và kiểm tra `enabled`; áp giới hạn đồng thời, request, output và timeout do server quản lý. Live phải được bật cho deployment này và gateway/credential phải có quota được owner chấp nhận. Thiếu điều kiện thì fail closed trước khi gọi provider. CRUD và test offline vẫn chạy khi live tắt.
2. **Resolve profile:** chốt snapshot `id/version/gateway/model/effort/secret_ref`; tra gateway trong registry server để lấy endpoint và giao thức được phép. Xác thực lại tổ hợp gateway/model/effort, rồi resolve API key cho đúng gateway. Không theo redirect sang host khác và không nhận endpoint từ message.
3. **Tạo nơi chạy:** mỗi lần gọi có thư mục riêng dưới `.forgerust/tmp/native-invoke/<invocation_id>/`, ID và root do server cấp. N6 chỉ cung cấp fixture synthetic dùng một lần; không tự gắn project thật hay workspace của Admin. Nếu bật tools, bind fixture/project/session phía server, đi qua FileService và overlay; không cấp shell, filesystem tùy ý hay `edit_commit` cho agent.
4. **Gọi runner:** handler chuyển message và cấu hình đã resolve cho native runner hiện có, không viết agent loop thứ hai. N6 cố định native Claude với `POST /v1/messages`; không suy luận runtime từ tên gateway, không fallback ACP. Sau này Codex có thể dùng lại profile nhưng chọn runtime/protocol qua entrypoint riêng, ngoài phạm vi N6.
5. **Kết thúc:** timeout hoặc client disconnect kích hoạt hủy, revoke trước drain và đợi cleanup bằng owner của invocation. Không suy ra `Closed` nếu thiếu bằng chứng. Discard overlay, dọn fixture; giữ metadata tối thiểu đã lọc theo policy. Không ghi message, reply thô, Bearer token, API key hoặc tool payload vào log hoặc DB.

## 4. API nghiệm thu N6 — tách khỏi API message

- **Một lần duyệt:** Admin gọi `POST /api/admin/agents/{id}/acceptance-runs` bằng Bearer token. Body chỉ nhận fingerprint gói đã chuẩn bị; gửi khóa chống trùng qua `Idempotency-Key`. Đây là phê duyệt và lệnh chạy cả đợt, không hỏi lại giữa các ca. Message của từng ca lấy từ fixture/gói synthetic, không nhận message tùy ý. CRUD và `/invoke` không thay thế lệnh này.
- **Ràng buộc gói:** fingerprint gắn với snapshot/version profile, binary đã pin, gateway/endpoint/model/effort, tham chiếu credential, `POST /v1/messages`, dữ liệu synthetic, bốn ca, giới hạn request/token/timeout/chi phí và hạn hiệu lực. Nếu profile bị tắt, fingerprint sai, gói hết hạn hoặc quota chưa xác nhận thì không gọi provider. Không đưa secret thô vào fingerprint hoặc báo cáo.
- **Runtime:** tạo thư mục riêng dưới `.forgerust/tmp/native-acceptance/<run_id>/`; fixture riêng cho từng ca. Ghi dấu nhận lệnh nguyên tử trước provider admission để POST song song không tạo hai run. Cùng khóa và cùng gói trả run cũ; cùng khóa nhưng khác gói trả `409`. Không tự retry hoặc chạy lại khi server restart; thiếu bằng chứng kết thúc thì giữ `UNCONFIRMED`. Tiến độ ở bộ nhớ; báo cáo đã lọc và dấu chống trùng để trên đĩa có giới hạn dung lượng và thời hạn giữ bao phủ hiệu lực gói. Không lưu runtime vào DB.
- **Xem kết quả:** POST trả `202` kèm `run_id`; `GET /api/admin/agents/{id}/acceptance-runs/{run_id}` trả trạng thái và báo cáo đã lọc cho Admin. Mỗi ca một attempt; chỉ ghi `LIVE_PASS` khi đủ bốn ca, cleanup hoàn tất và usage/chi phí đã đối soát. Quyền chạy không cấp `edit_commit`.

| Ca | Bằng chứng tối thiểu |
| --- | --- |
| A — Search/read/explain | Đúng fixture, checksum và range; tool call/result khớp; giải thích đúng dữ kiện synthetic |
| B — Overlay | Stage và đọc lại được, disk không đổi; đóng/discard xong không còn thay đổi staged |
| C-SSE — Hủy stream | Có text delta thật trước khi hủy; revoke trước drain; có bằng chứng kết thúc và cleanup |
| C-RPC — Hủy RPC | RPC được admit và còn chạy lúc hủy; revoke trước drain; receipt khớp invocation và xác nhận kết thúc, cleanup hoàn tất |

## 5. Thứ tự giao coder và tiêu chí bàn giao

1. **Migration + CRUD:** dùng quy trình tìm/đọc code của repo để xác định migration, router, middleware Admin và repository hiện có trước khi sửa. Chạy migration up/down/up trên DB riêng; test đủ CRUD, phân trang, Admin/non-Admin, tên trùng và update đồng thời với version cũ. Chứng minh CRUD không gọi provider và không lộ key.
2. **`/invoke` offline:** dùng test transport, kiểm tra message đến đúng runner với gateway/model/effort từ profile; Bearer token không ra provider, API key chỉ đến đúng gateway. Test profile tắt, message sai/quá lớn, secret sai scope, live tắt, timeout/disconnect, không có provider request khi admission thất bại, và cleanup fixture/overlay.
3. **Nghiệm thu offline qua API:** test chống trùng kể cả gọi song song, gói sai/hết hạn, không tự retry khi restart, báo cáo đã lọc và cleanup. Mock/preflight không phải live evidence.
4. **Bàn giao live:** cung cấp mẫu gọi API với biến token lấy từ môi trường an toàn, cách chuẩn bị profile/gói và cách xem báo cáo. Khi gateway, quota và gói sẵn sàng, owner dùng token Admin gọi một POST nghiệm thu. Không gọi provider live trong lúc code hoặc test offline.
