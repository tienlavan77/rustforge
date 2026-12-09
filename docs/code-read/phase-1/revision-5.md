# Code Read Phase 1 — Revision 5

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-1/revision-4.md`  
> Trạng thái: **PHASE 1 TARGETED PASS — FULL ALL-TARGETS FAIL/PARTIAL DO UNRELATED TARGETS**

## 1. Kết luận từ report hiện tại

Report đã hoàn tất Revision 4 và có evidence targeted đầy đủ cho `code_read`:

```text
cargo fmt --check                         PASS
cargo check --all-targets                 PASS (existing warnings only)
cargo test --lib code_read ...             PASS — 5 passed, 0 failed, 0 ignored
cargo test --test code_read ...            PASS — 5 passed, 0 failed, 0 ignored
cargo test --lib app_error ...             PASS — 3 passed, 0 failed, 0 ignored
cargo test --test search_code ...           PASS — 16 passed, 0 failed, 0 ignored
cargo test --test search_api ...            PASS — 5 passed, 0 failed, 0 ignored
cargo test --all-targets ...                FAIL/PARTIAL
 git diff --check                           PASS
```

Full suite đã chạy đến hết nhưng có hai target ngoài phạm vi Phase 1 bị lỗi:

```text
mcp_http_isolation::http_project_a_b_global_scope
  expected error code `skill_checksum_mismatch`, received null
  secondary subprocess status assertion failed

skills_api::live_project_skill_search_is_authenticated_and_isolated
  expected a project-scoped skill result, but none matched
```

Ngoài ra report ghi nhận test ignored:

```text
2 graph_reconciliation
1 worker_watcher
```

Do đó trạng thái đúng là:

```text
Phase 1 targeted acceptance: PASS
Full all-targets: FAIL/PARTIAL
Repository-wide acceptance: NOT PASS
```

Không được hạ targeted Phase 1 thành FAIL chỉ vì hai target không liên quan; đồng thời không được nâng full repository thành PASS.

## 2. Mục tiêu Revision 5

Revision 5 không mở thêm tính năng `code_read`. Mục tiêu là:

1. Xác minh hai failure full-suite thật sự nằm ngoài Phase 1.
2. Giữ evidence `code_read` độc lập và trung thực.
3. Phân loại ignored tests đúng cách.
4. Đồng bộ report để không claim toàn repo PASS.
5. Cho phép mở Phase 2 nếu owner chấp nhận targeted Phase 1 gate và ghi rõ full-suite limitation.

## 3. Hướng dẫn triage hai full-suite failures

### 3.1. `mcp_http_isolation` failure

Đây là MCP HTTP/Streamable HTTP isolation test, trong khi Phase 1 chỉ triển khai shared domain + FileService và report đã xác nhận MCP HTTP là ngoài phạm vi.

Coder cần kiểm tra tối thiểu để chứng minh failure không phải regression của `code_read`:

```bash
cargo test --test mcp_http_isolation http_project_a_b_global_scope \
  --no-fail-fast -- --nocapture --test-threads=1
```

Kiểm tra:

- test không import/call `modules::tools::code_read`;
- failure xảy ra ở HTTP skill/checksum behavior trước khi code-read domain được gọi;
- diff của Phase 1 không sửa MCP HTTP handler, registry, persistence hoặc HTTP policy;
- không có `code_read` raw filesystem access làm thay đổi HTTP scope.

Nếu đúng là unrelated, **không sửa trong revision này**. Tạo issue/revision riêng cho MCP HTTP isolation nếu cần. Không đổi expected error trong test để làm suite xanh và không xóa test.

Nếu triage phát hiện Phase 1 thực sự làm thay đổi shared error mapping gây ảnh hưởng HTTP, phải ghi failure là regression và dừng handoff Phase 2 cho đến khi xác minh xong. Không giả định “unrelated” chỉ vì tên target.

### 3.2. `skills_api` failure

Đây là project-scoped skill search/authentication test, không thuộc code-read domain. Coder cần chạy lại riêng để lấy log đầy đủ:

```bash
cargo test --test skills_api live_project_skill_search_is_authenticated_and_isolated \
  --no-fail-fast -- --nocapture --test-threads=1
```

Kiểm tra:

- failure có nằm trong skill search fixture/auth setup hay không;
- test có đi qua `modules::tools::code_read` hoặc `FileService::read_file_bounded` mới hay không;
- Phase 1 diff có sửa auth, skills API, project authorization hoặc skill search query không;
- failure có reproducible độc lập với `code_read` targeted tests không.

Nếu không liên quan, giữ nguyên failure và tạo follow-up riêng. Không sửa skill fixture hoặc authorization để phục vụ Phase 1.

### 3.3. Không mutate dữ liệu ngoài fixture

Khi rerun hai target:

- bind mọi fixture/project query bằng `project_id`;
- không sửa/xóa production relation/skill rows để test pass;
- không restart/kill process hoặc database ngoài fixture nếu chưa được ủy quyền;
- không log `DATABASE_URL`, token, password, Authorization header hoặc raw source.

## 4. Xử lý ignored tests

Report phải giữ riêng ignored tests:

```text
ignored: 2 graph_reconciliation, 1 worker_watcher
```

Coder cần xác định reason hiện tại của từng ignored test, nhưng không tự động bỏ `#[ignore]`.

Cho mỗi ignored test, ghi:

```text
file/test name
reason for ignore
whether reason is still valid
whether it is in Phase 1 scope
follow-up owner/revision if needed
```

Nếu test cần database/process/subprocess setup chưa có, ghi `NOT RUN/IGNORED`, không tính vào PASS. Chỉ mở test trong revision riêng khi có điều kiện chạy an toàn và acceptance contract đầy đủ.

## 5. Rà soát Phase 1 không bị regression

Chạy lại targeted commands sau khi triage, không sửa production code nếu không có regression cụ thể:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib app_error --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_code --no-fail-fast -- --nocapture --test-threads=1
cargo test --test search_api --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Phải xác nhận lại các invariant:

```text
- source read chỉ qua FileService::read_file_bounded;
- project_id được bind, không cross-project read;
- exclusion/path policy vẫn áp dụng;
- search -> read handoff dùng path/start_line/end_line/sha256;
- response checksum là actual checksum;
- stale_against_expected đúng;
- full-file limit, line limit và response-byte limit vẫn bounded;
- không có cache/TTL/fingerprint/watcher/MCP/daemon implementation.
```

## 6. Cập nhật report bắt buộc

Sau triage, cập nhật `docs/code-read/report.md` theo một trong hai kết quả:

### Nếu xác nhận hai failure unrelated

Giữ hoặc chuẩn hóa status:

```text
Phase 0 architecture decision: COMPLETE / DOCUMENTED
Phase 1 shared domain: IMPLEMENTED
Phase 1 targeted acceptance: PASS
Phase 1 targeted validation: PASS
Full all-targets: FAIL/PARTIAL — unrelated `mcp_http_isolation` and `skills_api` failures
Ignored: 2 graph_reconciliation, 1 worker_watcher
Repository-wide acceptance: NOT PASS
CodeCache/TTL/fingerprint/watcher/MCP/daemon: NOT OPENED
Remote CI: NOT VERIFIED
Production SLO: NOT CLAIMED
```

Ghi rõ “unrelated” chỉ sau khi đã rerun/inspect production path đủ để chứng minh. Nếu chưa triage, dùng `UNCLASSIFIED`, không dùng `unrelated`.

### Nếu phát hiện regression từ Phase 1

Không mở Phase 2. Ghi:

```text
Phase 1 targeted tests: PASS
Full all-targets: FAIL
Phase 1 regression status: OPEN
Phase 2 handoff: BLOCKED pending regression triage
```

Tạo revision sửa riêng, không che failure bằng cách nới assertion hoặc bỏ test.

## 7. Phase 2 handoff decision

Phase 2 có thể mở khi tất cả điều kiện sau đúng:

```text
1. code_read targeted acceptance vẫn PASS.
2. Search-to-read handoff đã có production parser/index evidence.
3. Hai full-suite failures đã được triage và chứng minh không liên quan,
   hoặc được owner chấp thuận là known unrelated failures.
4. Không có regression trong FileService, AppError hoặc project isolation.
5. report.md ghi rõ full all-targets không PASS.
6. Ignored tests được liệt kê riêng.
7. Handoff không claim repository-wide acceptance.
```

Nếu chưa đạt mục 3 hoặc 4, Phase 2 phải giữ `BLOCKED`.

## 8. Phạm vi tuyệt đối không mở trong Revision 5

```text
Không triển khai CodeCache.
Không thêm TTL/sweeper.
Không thêm fingerprint freshness.
Không sửa SourceWatcher.
Không đăng ký MCP code_read.
Không thêm HTTP route.
Không dựng daemon/bridge.
Không sửa mcp_http_isolation hoặc skills_api chỉ để full suite xanh,
trừ khi triage chứng minh trực tiếp đó là regression của Phase 1.
```

## 9. Evidence limitations

Giữ nguyên các giới hạn:

```text
Phase 0: architectural decision complete, no runtime claim.
Phase 1: targeted local acceptance PASS.
Full all-targets: FAIL/PARTIAL, not repository-wide PASS.
Ignored tests: not capability evidence.
Remote CI exact SHA: NOT VERIFIED.
Production SLO: NOT CLAIMED.
Phase 2+ runtime: NOT IMPLEMENTED unless a separate revision says so.
```
