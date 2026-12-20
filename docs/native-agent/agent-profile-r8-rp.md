# Native agent vertical slice — Implementation report
# Native agent vertical slice — Báo cáo triển khai

Ngày: 2026-12-15

## Đã triển khai / Implemented

- `/invoke` nhận `project_id` bounded và reject giá trị zero.
- Project được load server-side từ MariaDB; project không tồn tại hoặc inactive bị reject trước provider.
- Binding actor/profile/project được tạo và checksum kiểm tra server-side.
- `execute` đã chuyển từ `TurnRunner::text_only()` sang `NativeBridge::create` + `TurnRunner::integrated`.
- NativeBridge tạo MCP session theo actor/project, giữ FileService/overlay boundary và lifecycle cleanup của TurnRunner.
- Không thêm project vào body ngoài selector, không thêm runtime table, không truyền Admin Bearer lên provider.

## Kiểm tra / Validation

| Kiểm tra | Kết quả |
|---|---|
| `CARGO_TARGET_DIR=.forgerust/tmp/target-r8 cargo check --bin forgerust-server` | PASS |
| binding unit tests | PASS — 2 tests |
| `git diff --check` | PASS |
| router/MariaDB happy-path tool continuation | NOT RUN — chưa có fixture integration phù hợp |
| provider live/Remote CI | NOT RUN |

## Trạng thái / Status

Vertical slice production wiring đã có và fail-closed trước project/provider admission. Tuy nhiên chưa thể đánh dấu PASS OFFLINE đầy đủ vì chưa chạy router + auth + MariaDB loopback với provider SSE fixture để chứng minh tool_use/tool_result, overlay mutation, project isolation và client abort thực tế.

NativeBridge integrated path hiện có thể được gọi khi AppState/provider configuration hợp lệ; chưa có bằng chứng live provider. Lifecycle drain vẫn dùng retained task registry hiện có.

Trạng thái: **PARTIAL — production wiring implemented, integration evidence pending**.
## Hướng dẫn thử route và người chuẩn bị fixture N6 / Route preflight and fixture ownership

Có thể bắt đầu thử route sau khi chuẩn bị agent profile hợp lệ, project active, Admin token và server-owned InvokeConfiguration. Request mẫu:

    curl -X POST http://localhost:3300/api/admin/agents/<AGENT_ID>/invoke \
      -H "Authorization: Bearer $ADMIN_TOKEN" \
      -H "Content-Type: application/json" \
      -d '{"project_id":10,"message":"Đọc README.md và tóm tắt nội dung"}'

Không ghi token, API key hoặc secret vào report. Nếu profile/configuration chưa hợp lệ, route phải fail closed trước provider.

Fixture N6 offline phải do agent tự soạn kế hoạch, viết harness và cung cấp lệnh chạy; không yêu cầu người dùng tự thiết kế fixture. Harness không phải agent profile và không gọi provider live. Kế hoạch fixture gồm:

- disposable MariaDB schema/project active và dữ liệu profile tối thiểu;
- authenticated Admin principal trong test context;
- loopback Anthropic Messages SSE server trả text delta, tool_use, tool result continuation và end_turn;
- project root disposable dưới .forgerust/tmp;
- request counter/redaction recorder không chứa secret;
- cleanup assertion cho project/session/overlay sau terminal, abort và shutdown.

Agent chịu trách nhiệm chuẩn bị source fixture, disposable project data, loopback SSE script, request counter, lệnh chạy targeted và cleanup verification. Kế hoạch chi tiết nằm tại docs/native-agent/n6-offline-fixture-plan.md. Môi trường chỉ cần cung cấp DATABASE_URL/schema disposable cùng quyền MariaDB cần thiết; không cần người dùng tự thiết kế fixture. N6 offline không cần API key thật. Owner chỉ cung cấp runtime configuration hợp lệ nếu muốn chạy live provider.
## R8 implementation update — 2026-12-15

### Tóm tắt báo cáo hiện tại / Existing report summary

R8 trước đó ở trạng thái PARTIAL: vertical slice `/invoke` và NativeBridge integrated đã có, nhưng chưa có bằng chứng router + auth + MariaDB loopback với SSE fixture. Provider live và Remote CI chưa chạy. Các giới hạn đó vẫn giữ nguyên.

### Thay đổi lần này / Changes

- Giữ transport Anthropic Messages cố định tại `/v1/messages` với `x-api-key`, `anthropic-version`, `Accept: text/event-stream`, redirect/proxy/retry bị tắt.
- Thêm diagnostic bounded ở boundary request/response: chỉ ghi `request_number`, `request_tools_count`, `model_configured`, `endpoint_path`, HTTP status và content type class; không ghi key, prompt, transcript, URL credential hoặc raw body.
- Thêm `MessagesRequest::tools_count()` để chứng minh catalog tool được gửi mà không lộ schema/payload.
- Không nới decoder sang Chat Completions/Responses và không thêm fallback ACP/CLI.
- Profile transport vẫn giữ kiểm tra `effort` theo profile; chưa tự ý tắt `output_config` khi chưa có fixture chứng minh gateway không hỗ trợ.

### Validation

| Kiểm tra | Kết quả |
|---|---|
| `cargo fmt --all` | PASS |
| `cargo check --bin forgerust-server` | PASS |
| `cargo test --lib modules::agent::anthropic::tests --no-fail-fast -- --test-threads=1` | PARTIAL: 21 passed, 18 failed |
| Decoder/HTTP SSE unit tests | PASS — valid text, tool continuation, fragmented frames, cancellation and content-type guards |
| Integrated N4/N5/N6 tests | BLOCKED by local control-plane dotenv syntax: `~/.config/forgerust/.env` rejected with redacted syntax error |
| Live `/invoke` greeting | NOT RUN — server was not listening on `127.0.0.1:3300` during validation |
| Provider live / Remote CI | NOT RUN |

### Acceptance

R8 remains **PARTIAL / BLOCKED BY ENVIRONMENT**. The first normal-greeting acceptance is not claimed: no production route response was received. The new diagnostics will make the next run distinguish request tools count, response status/content type, and decoder stage without exposing secrets. The remaining 18 failures are configuration/test-environment failures or live-child evidence failures, not evidence that the Anthropic decoder accepts an incompatible protocol.
