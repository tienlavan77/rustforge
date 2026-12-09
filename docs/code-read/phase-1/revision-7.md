# Code Read Phase 1 — Revision 7

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-6.md`  
> Trạng thái: **PHASE 1 TARGETED PASS — HANDOFF READY**

## Kết luận nhanh

Không cần kiểm tra lặp lại nữa nếu không có code change mới. Report đã đủ evidence cho Phase 1 targeted:

```text
code_read unit: 5 passed
code_read integration: 5 passed
app_error unit: 3 passed
search_code: 16 passed
search_api: 5 passed
FileService boundary: verified
search -> read handoff: verified
```

Full repository suite vẫn giữ:

```text
FAIL/PARTIAL: mcp_http_isolation, skills_api
ignored: graph_reconciliation x2, worker_watcher x1
Repository-wide acceptance: NOT PASS
```

Hai failure đã được rerun và chứng minh không import/call `code_read`; không sửa chúng trong Phase 1.

## Hướng dẫn chỉnh sửa

### 1. Không lặp lại validation đã pass

Không cần rerun toàn bộ các lệnh sau nếu không có thay đổi production/test:

```text
cargo test --lib code_read
cargo test --test code_read
cargo test --lib app_error
cargo test --test search_code
cargo test --test search_api
```

Chỉ chạy lại khi có code change mới hoặc owner yêu cầu. Nếu chạy lại, ghi exact command/result, không thay đổi status đã có evidence.

### 2. Không sửa code Phase 1

Giữ nguyên:

- `ReadCodeRequest` / `ReadCodeResponse`.
- `FileService::read_file_bounded`.
- AppError mapping.
- Path/exclusion/project isolation.
- SHA-256 và `stale_against_expected`.
- Production `code_search -> code_read` handoff.

Không thêm hoặc thay đổi:

```text
CodeCache / TTL / fingerprint / watcher
MCP registration / HTTP route / daemon bridge
```

Các mục này thuộc Phase 2+.

### 3. Đồng bộ report nếu cần

Nếu chỉnh report, giữ đúng status:

```text
Phase 0: COMPLETE / DOCUMENTED, no runtime claim
Phase 1 targeted acceptance: PASS
Phase 1 handoff: READY after owner acceptance
Full all-targets: FAIL/PARTIAL
Repository-wide acceptance: NOT PASS
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Không dùng `full PASS`, `repository PASS` hoặc `Phase 1 fully validated`.

### 4. Không xử lý failure ngoài phạm vi

Không sửa:

```text
mcp_http_isolation::http_project_a_b_global_scope
skills_api::live_project_skill_search_is_authenticated_and_isolated
```

Đây là workstream riêng. Không nới assertion, bỏ test, sửa fixture hoặc đổi expected error để làm full suite xanh.

Giữ ignored tests là evidence riêng:

```text
2 graph_reconciliation — cần R6_ISOLATED_DATABASE_URL
1 worker_watcher — publication row còn blocked
```

Không bỏ `#[ignore]` trong Phase 1.

## Quyết định handoff

Phase 1 có thể đóng ở mức **targeted local acceptance**. Phase 2 có thể bắt đầu sau owner acceptance của hai known unrelated failures.

Phase 2 sẽ triển khai riêng:

```text
CodeCache trong forgerust-server
500 MB global capacity
key = (project_id, normalized_relative_path)
miss = FileService full read -> cache full content -> excerpt
hit = slice từ full cached content
```

## Definition of Done Revision 7

```text
1. Không có code change mới cần sửa trong Phase 1.
2. Targeted evidence hiện tại được giữ nguyên.
3. Full-suite FAIL/PARTIAL được ghi trung thực.
4. Ignored tests không được tính là PASS.
5. Phase 0 không bị hiểu thành runtime implementation.
6. Phase 2+ chưa được claim đã triển khai.
7. Có thể chuyển sang kế hoạch/implementation Phase 2 sau owner acceptance.
```
