# Phase N6 — Revision 4: Hướng dẫn nối whole-flow offline

## Trạng thái đầu vào

Revision 3 đã có collector bounded, child SIGINT ownership và loopback native runtime; 6 test mục tiêu pass. Tuy nhiên N6 vẫn `PARTIAL`: whole-flow A/B từ binary CLI tới provider test transport, trusted admission/revoke/receipt evidence và live A/B/C chưa có. Không dùng smoke `OK`, event count, loopback unit flow hoặc binary preflight để nâng trạng thái.

## Mục tiêu Revision 4

Nối đầy đủ đường offline:

```text
CLI native route
  → test-only Anthropic Messages transport
  → native orchestrator
  → BoundMcpSession / production dispatcher
  → FileService + overlay
  → collector và cleanup evidence
```

Test transport phải là seam chỉ dành cho test, không thể bật từ production CLI bằng env cấu hình thông thường, không làm đổi `/v1/messages`, auth, SSE decoder hoặc model validation. ACP `claude`/`codex` giữ nguyên; không fallback và không thêm OpenAI/Codex Responses vào N6.

## Hướng dẫn triển khai

### 1. Khảo sát và khóa boundary

Dùng `code_search` với `include_related: true`, sau đó `code_read` kèm SHA cho CLI native route, provider factory/open, orchestrator, `BoundMcpSession`, dispatcher admission/revoke, FileService overlay, receipt và collector. Sau mỗi thay đổi phải search/read lại symbol và test với checksum mới. Nếu index chưa có helper riêng, dùng `file_read` hẹp và ghi rõ fallback.

Không sửa khi chỉ thiếu quan sát. Mọi function/test/code file mới phải có comment Anh–Việt theo quy ước ForgeRust.

### 2. Test-only provider seam

- Tạo seam dependency injection rõ ràng cho test provider, giới hạn trong `#[cfg(test)]`/test-support hoặc constructor private chỉ test gọi được.
- Provider fake phải emit SSE hợp lệ với text delta, `tool_use`, matching `tool_result` continuation và terminal `end_turn`; giữ tool input tổng hợp nhỏ.
- Có thể giữ stream pending sau delta cho ca C, nhưng latch chỉ tồn tại trong test server; production transport không biết endpoint test.
- Assert request method/path/header contract ở seam (`POST /v1/messages`, API version, auth redacted); không dump raw header/key/body.
- Không dùng HTTP fake để chứng minh first-party/gateway live. Không retry tự động trong acceptance harness.

### 3. Whole-flow ca A và B

Tạo project/schema/actor disposable bằng fixture production, root nằm dưới `.forgerust/tmp`; không dùng project 10 hay DB user ứng dụng. Seed qua FileService, index qua parser/repository production và chờ checksum/index hiện hành; không chèn symbol/graph row trực tiếp.

- **A — read:** chạy binary native route thật với transport seam; thu collector stdout/stderr đồng thời. Đối chiếu `code_search`/`code_read` checksum, `file_read` range, project/session scope, tool invocation/result correlation và continuation validator. Explanation chỉ được PASS khi tool/result và terminal đều hợp lệ.
- **B — stage:** gửi một chỉnh sửa nhỏ qua tool stage. Đọc lại cùng path từ session overlay; đọc snapshot disk độc lập qua FileService host. Xác nhận overlay thay đổi đúng, disk checksum trước/sau không đổi, không `edit_commit`, không publication. Sau đó revoke/discard và await cleanup.

Collector không lưu prompt, source content, tool args/results, raw IDs hay credentials; report chỉ lưu hash/boolean/count đã được phép.

### 4. Trusted evidence cho ca C

Mở rộng đúng boundary hiện có để trả evidence invocation-specific:

1. Admission gate ghi receipt khi dispatcher thật chấp nhận invocation, không dùng `bridge_call_authorized` pre-call thay thế.
2. Revoke diễn ra trước drain; publication gate đóng đồng bộ với cancel.
3. Receipt được phát sau dispatcher termination thực tế hoặc bằng chứng admission bị ngăn; mapping phải theo invocation, không chỉ theo event count.
4. `Closed` chỉ khi session/pool cleanup trusted hoàn thành; mismatch/framing error/thiếu evidence giữ `Unconfirmed`.
5. Khi cancel: delta thật → signal nhận → runtime cancel → revoke → drain → receipt/Unconfirmed → session close → pool close. Terminal thắng trước signal thì không phải ca cancel PASS.

Không kill query/domain operation tùy tiện, không mở thêm DB privilege, không gọi `KILL QUERY`, không đổi statement deadline N4. Cancellation không phải rollback; disk/overlay assertions vẫn phải kiểm tra riêng.

### 5. Validation hẹp

Chỉ chạy theo boundary mới:

```bash
cargo test --test native_acceptance_harness -- --test-threads=1
cargo test --lib native_n6_runtime_child_sigint -- --test-threads=1
cargo test --lib <test-whole-cli-flow> -- --test-threads=1
cargo check --bin forgerust
cargo fmt --all
cargo fmt --all --check
git diff --check
```

Tên test phải được xác minh sau khi search; không chạy full suite, không chạy lại N4 DB-lock matrix nếu không chạm receipt/statement deadline. Giữ Cargo cache/incremental. Báo cáo pass/fail/ignored riêng; test loopback chỉ là local evidence.

## Điều kiện live sau Revision 4

Chỉ sau khi whole-flow offline và trusted evidence pass, operator mới duyệt riêng gateway/model, fixture tổng hợp, nội dung tool/request, token/timeout, số request tối đa và budget. Khi được duyệt, chạy A/B/C mỗi ca một lần bằng binary workspace exact artifact; không tự retry. Nếu provider thực tế chỉ có `/v1/responses`, dừng `BLOCKED: protocol mismatch` và tạo adapter/acceptance riêng ngoài N6.

Không commit/push hoặc cài lại CLI trong Revision 4 nếu chưa được yêu cầu.
