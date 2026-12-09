# Line-Number Metadata & Report Sync — Revision 1

> Ngày: 2026-12-07  
> Tài liệu đối chiếu: `docs/search-code/last-phase/report.md`, `docs/search-code/plan-line-numbers.md`, `docs/search-code/report-register.md`  
> Trạng thái: **IMPLEMENTATION PASSED (targeted), CẦN ĐỒNG BỘ REPORT & CHẠY ĐỦ VALIDATION POLICY**

## 1. Mục tiêu

Phần triển khai `start_line`/`end_line` đã pass các test targeted (`search_code`, `search_api`, `mcp_cli_tools_local_mutation`, `mcp_reconciliation`), nhưng `docs/search-code/last-phase/report.md` hiện có 5 điểm mâu thuẫn giữa các mục đầu (trạng thái cũ) và Mục 17 (trạng thái mới). Coder cần chạy bổ sung validation còn thiếu và đồng bộ lại `report.md`.

## 2. Các việc coder cần làm

### 2.1. Chạy bổ sung validation còn thiếu theo Mục 11 của `report.md`

Vì Mục 17 có sửa production code (`src/modules/code_index/search_repository.rs`, `src/modules/tools/code_search.rs`, `src/cli/commands/project.rs`), chạy thêm hai lệnh sau để đủ Validation policy:

```bash
cargo fmt --check
cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1
```

Ghi lại exact command, exit code và kết quả pass/fail/ignored vào Mục 17 của `report.md` (và cập nhật `benchmark-report.md` nếu chạy benchmark mới).

### 2.2. Đồng bộ trạng thái MCP `code_search` trong `docs/search-code/last-phase/report.md`

Hiện Mục 1 (dòng 35), Mục 8 (dòng 287–302), Mục 9 (dòng 340), Mục 13 (dòng 412) vẫn ghi `MCP code-search adapter: NOT OPENED / OUT OF SCOPE hiện tại`, mâu thuẫn trực tiếp với Mục 17 (dòng 581, 595) và `docs/search-code/report-register.md`.

Cập nhật thống nhất ở cả 4 mục trên bằng cách tách rõ 2 transport:

```text
MCP stdio code-search adapter: PASS (project-scoped default built-in; see docs/search-code/report-register.md)
MCP HTTP / Streamable HTTP code-search: OUT OF SCOPE hiện tại
```

Không xóa ghi nhận lịch sử ở Mục 14–16; chỉ ghi rõ đó là trạng thái tại thời điểm Revision 10–14.

### 2.3. Cập nhật Mục 2 (`Implementation boundary hiện tại`) trong `report.md`

Bổ sung nhánh MCP stdio vào sơ đồ shared domain:

```text
MCP stdio
  -> SearchRequest
  -> modules::tools::code_search::search
  -> SearchResponse (structuredContent)
```

và bổ sung các file boundary liên quan (`src/modules/mcp/server.rs`, `src/modules/mcp/persistence.rs`, `src/modules/mcp/registry.rs`), giữ nguyên invariant: không SQL/ranking/scan riêng, không cho caller override `project_id`, không trả raw source.

### 2.4. Gắn rõ mốc thời gian cho các đoạn lịch sử dễ gây hiểu nhầm

- **Mục 3 (dòng 84):** cập nhật rằng `search_code` (16 passed) và `search_api` (5 passed) đã được chạy fresh lại ở Mục 17 (2026-12-07), không còn chỉ carried forward từ Revision 11.
- **Mục 16 (dòng 539):** ghi rõ `"current diff only touches search benchmark/query-builder code"` là trạng thái *tại thời điểm Revision 14* (trước khi mở MCP stdio `code_search` và `start_line`/`end_line`).

### 2.5. Dọn ghi chú working tree ở cuối Mục 17 (dòng 601–603)

- Bỏ nhận xét mơ hồ về `CLAUDE.md` (đây là file hướng dẫn agent được chủ động thêm).
- Chỉ giữ các thông tin thuộc phạm vi code-search & validation evidence.

## 3. Các giới hạn bắt buộc giữ nguyên (không đổi status)

```text
Overall last phase: OPEN pending explicit acceptance decision
Full all-targets: PARTIAL/BLOCKED (mcp_http_isolation, skills_api)
Remote CI exact SHA: NOT VERIFIED
Controlled cold database: NOT AVAILABLE
Production SLO: NOT CLAIMED
Cursor pagination: DEFERRED / NOT OPENED
Cache: DEFERRED / NOT OPENED
FULLTEXT/projection: DEFERRED
MCP HTTP / Streamable HTTP: OUT OF SCOPE
```

## 4. Definition of Done

```text
1. `cargo fmt --check` và `cargo test --test search_benchmark --no-fail-fast -- --nocapture --test-threads=1` chạy xong và PASS (0 failed, 0 ignored).
2. Mục 1, 2, 3, 8, 9, 13, 17 trong `docs/search-code/last-phase/report.md` nhất quán: MCP stdio code-search là PASS (project-scoped), MCP HTTP giữ OUT OF SCOPE.
3. Các phần lịch sử (Revision 6–14) được giữ nguyên và gắn nhãn mốc thời gian rõ ràng, không xóa evidence cũ.
4. `git diff --check` PASS; không claim Phase 4 full PASS, full all-targets PASS, remote CI hay production SLO.
```
