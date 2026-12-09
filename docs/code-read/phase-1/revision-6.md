# Code Read Phase 1 — Revision 6

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-5.md`  
> Trạng thái: **PHASE 1 TARGETED PASS — HANDOFF READY; REPOSITORY-WIDE SUITE VẪN FAIL/PARTIAL**

## 1. Kết luận

Report hiện tại đã hoàn tất triage Revision 5:

```text
code_read targeted tests: PASS
search -> code_read handoff: PASS
FileService/AppError/project isolation: PASS
mcp_http_isolation: unrelated known failure
skills_api: unrelated known failure
ignored tests: documented separately
full all-targets: FAIL/PARTIAL, not PASS
```

Không cần tiếp tục lặp lại các test Phase 1 đã pass. Không sửa `mcp_http_isolation` hoặc `skills_api` trong revision này vì chúng không import/call `code_read` và không nằm trong diff Phase 1.

## 2. Hướng dẫn chỉnh sửa tối thiểu

### 2.1. Không sửa production code Phase 1 nếu không có regression mới

Giữ nguyên các artifact đã được xác nhận:

```text
src/modules/tools/code_read.rs
ReadCodeRequest / ReadCodeResponse
FileService::read_file_bounded
AppError mapping
code_search -> code_read integration test
tests/code_read.rs
```

Không refactor hoặc đổi contract chỉ để tạo thêm diff. Không thêm cache, TTL, fingerprint, watcher, MCP, HTTP hoặc daemon code vào Phase 1.

### 2.2. Đồng bộ report về trạng thái cuối

`docs/code-read/report.md` phải giữ chính xác:

```text
Phase 0 architecture decision: COMPLETE / DOCUMENTED
Phase 1 targeted acceptance: PASS
Full all-targets: FAIL/PARTIAL
Repository-wide acceptance: NOT PASS
CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Hai failure phải được mô tả là **unrelated known failures** chỉ vì đã có evidence độc lập:

```text
mcp_http_isolation -> skill/MCP HTTP path
skills_api -> skill search/auth path
```

Không dùng các failure này làm bằng chứng chống lại `code_read`; cũng không dùng targeted PASS để claim toàn repository PASS.

### 2.3. Giữ ignored tests ngoài acceptance

Không bỏ `#[ignore]`, không đổi fixture và không tính ignored tests vào PASS. Giữ nguyên lý do:

```text
graph_reconciliation: cần R6_ISOLATED_DATABASE_URL/database disposable
worker_watcher: code_index_tests publication stage còn blocked
```

Nếu muốn sửa hai test này, tạo workstream/revision riêng; không gộp vào Phase 1.

## 3. Phase 1 Definition of Done

Phase 1 được xem là hoàn tất ở mức targeted local acceptance khi:

```text
1. code_read đọc source chỉ qua FileService.
2. Path policy, exclusion và project isolation đã có production-path evidence.
3. Line range, UTF-8, bounds và checksum/stale semantics đã pass.
4. code_search -> code_read dùng path/start_line/end_line/sha256 đã pass.
5. AppError mapping đã có test.
6. targeted validation và git diff --check PASS.
7. full all-targets failure được ghi rõ, không bị claim thành PASS.
```

## 4. Quyết định handoff

Cho phép mở Phase 2 **sau owner acceptance** của known unrelated full-suite failures. Phase 2 phải bắt đầu bằng kế hoạch riêng, không sửa lại Phase 1 contract:

```text
Phase 2 -> CodeCache trong forgerust-server
          capacity 500 MB
          key (project_id, normalized_relative_path)
          miss đọc full file qua FileService rồi cache trước response
          hit slice từ full cached content
```

Phase 2 chưa được claim đã triển khai trong `report.md`.

## 5. Validation nếu cần xác nhận cuối

Chỉ rerun nhanh targeted checks khi có code change mới:

```bash
cargo fmt --check
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Không cần rerun full all-targets chỉ để lặp lại known unrelated failures, trừ khi owner yêu cầu. Nếu rerun, ghi exact result và vẫn giữ `FAIL/PARTIAL` nếu hai failure còn tồn tại.

## 6. Evidence limitations

```text
Phase 0: architecture decision complete; no runtime implementation claim.
Phase 1: targeted local acceptance PASS.
Full repository test suite: FAIL/PARTIAL due unrelated known failures.
Ignored tests: not capability evidence.
Remote CI exact SHA: NOT VERIFIED.
Production SLO: NOT CLAIMED.
Phase 2+ runtime: NOT IMPLEMENTED.
```
