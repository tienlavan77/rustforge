# Agent profile R2 — Báo cáo triển khai

Ngày: 2026-12-14  
Tài liệu: [agent-profile-r2.md](agent-profile-r2.md)  
**Kết quả: PASS nghiệm thu R2 offline trong phạm vi kiểm thử mục tiêu. N6 live: PARTIAL, chưa nghiệm thu.**

## 1. Tóm tắt báo cáo trước

Đã đọc lại `agent-profile-rp.md` trước khi viết báo cáo này. R0/R1 ghi nhận migration `agents`, CRUD Admin, DTO che `secret_ref`, phân trang bounded và optimistic version guard. Bằng chứng cũ gồm format/check, ba test AppError và diff check; chưa có bằng chứng CRUD/MariaDB integration, migration up/down/up, invoke, gateway/secret registry hoặc cancellation/cleanup HTTP.

`agent-profile-r2-rp.md` chưa tồn tại khi bắt đầu; đây là báo cáo riêng mới theo hậu tố `-rp`. Không sửa lịch sử trong báo cáo R0/R1.

## 2. Phần đã triển khai

- Thêm `POST /api/admin/agents/{id}/invoke` vào router Admin, giữ authentication và RBAC hiện có.
- Request chỉ nhận `message`, dùng strict deserialization; từ chối field override, message rỗng và quá giới hạn byte. Có body limit trước deserialize, validation sau parse và lỗi request đã lọc.
- Principal lấy từ middleware; handler chỉ truyền actor đã xác thực, profile ID và message sang service. Header/Bearer token không được chuyển tới runner, registry hoặc transport.
- Chốt snapshot record/profile version. Kiểm tra enabled/version trước admission; continuation dùng snapshot đã chốt, không đọc lại cấu hình profile sau mỗi tool.
- Thêm seam `GatewayRegistry` và `SecretStore`: kiểm tra gateway/protocol/model/effort, resolve secret theo đúng gateway/reference. Không coi gateway là URL hoặc secret_ref là API key.
- Reuse `AnthropicTransport`, decoder Messages SSE, `NativeBridge` và `TurnRunner`; handler không có agent loop riêng. Endpoint HTTPS Messages được host chọn; không redirect, retry, ACP fallback hoặc Responses adapter.
- Optional effort đi vào `output_config.effort` sau allowlist và validation. `None` giữ payload mặc định.
- Mỗi invocation có UUID server cấp và root riêng tại `.forgerust/tmp/native-invoke/<uuid>/`. FileService tạo/dọn root và đọc/ghi fixture tổng hợp. Dispatcher có binding project/session thật.
- Fixture đăng ký project metadata tạm để dùng dispatcher hiện có; chỉ chứa dữ liệu tổng hợp. Record được xóa sau cleanup xác nhận. Không thêm bảng runtime, không lưu prompt, transcript, kết quả, token/key hoặc usage vào DB.
- Có overlay staged để đọc lại thay đổi; catalog không cấp `edit_commit`. Sau lượt gọi phải close/discard overlay, dọn fixture và project metadata trước khi trả thành công.
- Giới hạn tối đa bốn invocation đồng thời; task được giữ trong registry để tiếp tục cleanup khi HTTP future bị drop. Shutdown server chờ registry cleanup trước khi đóng database pool.
- Hủy đi qua Cancellation của runner, revoke/drain theo lifecycle sẵn có. Cleanup chưa xác nhận trả lỗi, giữ root để đối soát; không suy ra provider đã dừng hoặc đánh dấu live pass.
- Response thành công chỉ có invocation_id và text đã lọc. API key được redact nếu bị echo; output sau redaction vẫn bị giới hạn. Lỗi dùng AppError chung với 422/429/502/503/504.
- CRUD create/update đọc lại trong cùng transaction với phép ghi. Reject version 0/u64::MAX. Giữ microsecond khi decode timestamp bằng `DATETIME(6)`; update thất bại không thay đổi version/updated_at.

## 3. File thêm/sửa

Thêm:

- `src/modules/agent_profiles/gateway.rs`
- `src/modules/agent_profiles/invoke.rs`
- `src/modules/agent_profiles/tests.rs`
- `docs/native-agent/agent-profile-r2-rp.md`

Sửa:

- `src/modules/agent_profiles/{mod,handler,service,repository}.rs`
- `src/modules/agent/anthropic.rs`, `anthropic/payload.rs`
- `src/modules/agent/bridge.rs`: chỉ mở visibility của module fixture cfg(test) để tái sử dụng schema disposable.
- `src/modules/files/agent_workspace.rs`
- `src/shared/error/{app_error,error_code}.rs`
- `src/bootstrap/startup.rs`

Migration R0 không bị thay đổi. Các code file có summary/function documentation Anh–Việt. Đọc/ghi thay đổi qua FileService/MCP; rustfmt nhận source trong memory và output được stage lại qua FileService. Đã dùng code_search → code_read để đối chiếu route, runtime, registry, payload và test; khi index chưa có method mới, đọc bounded source qua file_read.

## 4. Bằng chứng R2 chạy thật offline

Test chạy trong lib để loopback và barrier nằm hoàn toàn trong cfg(test), không có biến môi trường production bật transport giả. Đây là HTTP/SQL integration chạy với router, JWT middleware, role từ MariaDB, dispatcher/overlay và decoder production; provider upstream là loopback giả lập.

| Ca | Kết quả và phạm vi |
| --- | --- |
| HTTP native | 401/403; 404/409; message rỗng/quá lớn/override 400; gateway/model/effort/secret scope sai 422 trước provider request |
| Snapshot | Xóa profile sau admission; hai request provider trong cùng lượt vẫn dùng snapshot model/effort gốc |
| Secret | Sentinel chỉ ở x-api-key của loopback; Admin Bearer không có trong upstream headers/payload; secret echo được redact khỏi response |
| Tool continuation | file_read qua dispatcher thật; tool_use/tool_result giữ đúng provider ID; terminal end_turn trước success |
| Overlay | write_file → file_read trả source staged; đọc disk qua FileService vẫn ORIGINAL; close/discard và xóa root sau kết thúc |
| Failure matrix | SSE lỗi, HTTP 500, redirect, tool không được phép, timeout, HTTP future bị drop đều không trả success; không retry/redirect; fixture metadata được dọn |
| RPC cancellation | HTTP bị hủy khi write_file thật dừng tại publication gate; receipt RPC 3 = CooperativelyStopped; không publish candidate, không tiếp tục provider; cleanup xong trước drain kết thúc |
| CRUD regression | DTO create/get/list/update không có secret_ref; page/limit/total và cap 100; hai update cùng version cho đúng một 200 và một 409; unique-name race cho một 201 và một 409 |
| Migration | up → insert/read/update/delete → down → up trên schema disposable; bảng sau up cuối rỗng |
| Correlation/replay | Test contract native hiện có tiếp tục PASS, gồm correlation, replay, EOF, stop và cancellation |

Mọi user/role/project fixture của lượt PASS nằm trong schema disposable do Fixture tạo; không seed user vào schema ứng dụng. Các lượt PASS cuối gọi cleanup schema và root. Không gọi provider thật, không tiêu ngân sách gateway.

## 5. Validation mục tiêu

Mỗi hàng là một command độc lập, không ghép các lượt thành một full-suite PASS.

| Command | PASS | FAIL | IGNORED |
| --- | ---: | ---: | ---: |
| `cargo test --lib modules::agent_profiles::tests --no-fail-fast -- --test-threads=1` | 7 | 0 | 0 |
| `cargo test --lib modules::agent::anthropic::tests::http_ -- --test-threads=1` | 4 | 0 | 0 |
| `cargo test --lib modules::agent::tests -- --test-threads=1` | 8 | 0 | 0 |
| `cargo test --lib shared::error::app_error::tests -- --test-threads=1` | 3 | 0 | 0 |

- `cargo fmt --all --check`: PASS.
- `cargo check --bin forgerust-server`: PASS.
- `git diff --check`: PASS.
- Chỉ có warning dead-code đã có trong readiness, project repository và code-read cache.
- Full workspace/all-target tests: **NOT RUN**, theo giới hạn người dùng.
- Remote CI, UI Codex/Claude, provider live: **NOT RUN**.

### Lỗi phát hiện và sửa trong quá trình validation

- Lượt build test ban đầu sai relative path include migration: đã sửa.
- Một lượt CRUD có 4 PASS/1 FAIL vì `CAST(... AS DATETIME)` mất microsecond; đã sửa `DATETIME(6)`, sau đó chạy lại cả nhóm R2 đạt 7 PASS.
- Lượt CRUD FAIL dừng trước cleanup của fixture cũ; không xóa schema tồn dư theo prefix vì không giữ được ownership ID của lượt đó. Đây là giới hạn cleanup của attempt thất bại ban đầu; các lượt PASS cuối có cleanup tường minh.
- Sau kiểm tra output redaction, bổ sung guard giới hạn byte sau redaction và chạy lại nhóm R2: **7 PASS, 0 FAIL, 0 IGNORED**.

## 6. Cách tích hợp deployment và giới hạn nghiệm thu

AppState mặc định chưa được cấp registry/secret store/quyền live nên invoke fail closed với 503 cho profile enabled; không tự lấy key hoặc gateway từ request hay tự bật live qua CRUD. Theo seam được R2 cho phép, embedding server cấu hình trước khi tạo router bằng:

```rust
state.agent_profiles = state.agent_profiles
    .with_invocation_configuration(configuration);
```

`configuration` chứa registry và secret-store do server sở hữu, cờ enable/quota đã được owner xác nhận. Loopback/barrier test không tồn tại trong build production. R2 chưa cung cấp driver secret-store của deployment hoặc biến môi trường tự bật provider.

Mẫu HTTP sau khi deployment đã cấp các boundary đó:

```bash
curl -sS -X POST "$FORGERUST_URL/api/admin/agents/$AGENT_ID/invoke" \
  -H "Authorization: Bearer $FORGERUST_ADMIN_TOKEN" \
  -H 'Content-Type: application/json' \
  --data '{"message":"Đọc sample.md và giải thích fixture tổng hợp."}'
```

**Có thể nghiệm thu R2 offline** với evidence ở mục 4–5. Chưa tuyên bố deployment live sẵn sàng, cleanup mọi schema lịch sử hoặc N6 LIVE_PASS. Acceptance-runs API, owner consent packet, quota/billing gateway và bốn ca live A/B/C-SSE/C-RPC vẫn thuộc phần nghiệm thu N6 riêng. Không commit/push, không rebuild/cài CLI và không sửa report ngoài file R2 này.
