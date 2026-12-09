# Code Read Repair — Revision 2: sửa project context mismatch

> Ngày: 2026-12-08  
> Phạm vi: MCP tool bridge/session context cho `code_search` → `code_read`  
> Trạng thái: **REPAIR GUIDANCE — CHƯA XÁC NHẬN CODE ĐÃ SỬA**

## 1. Vấn đề cần sửa

Một số lần gọi tool có kết quả:

```text
code_search: PASS
  project_id: 10
  path/start_line/end_line/sha256 hợp lệ

code_read với cùng metadata: project_context_mismatch
```

Trong khi đó MCP stdio production path đã có test handoff thành công khi binary được khởi động với project binding. Vì vậy vùng cần sửa là **MCP tool bridge/session context propagation**, không phải `FileService` hoặc `CodeCache`.

## 2. Nguyên tắc security bắt buộc

Phân biệt hai loại project context:

```text
trusted project context
  - được MCP server bind khi tạo session
  - được phép dùng để tạo ReadCodeRequest nội bộ

caller argument project_id
  - do tool caller gửi
  - không được dùng làm authorization
```

Không sửa lỗi bằng các cách sau:

```text
- chấp nhận arguments.project_id;
- dùng project_id trong search result làm quyền đọc;
- fallback về current directory hoặc project mặc định;
- bỏ lỗi project_context_mismatch;
- bỏ project_id khỏi CodeCacheKey.
```

## 3. Thiết kế sửa được khuyến nghị

### 3.1. Bind một trusted context khi tạo MCP session

Tạo hoặc chuẩn hóa context nội bộ:

```rust
struct TrustedProjectContext {
    project_id: u64,
    session_id: String,
}
```

Luồng tạo context:

```text
--project-id hoặc --project-root
  -> resolve project
  -> validate project
  -> create TrustedProjectContext
  -> bind context vào MCP session
```

Nếu không resolve được project:

```text
project_context_required
```

Không tạo trusted context từ `project_id` trong arguments của từng tool call.

### 3.2. Dùng cùng context cho cả hai tool

Production flow phải nhất quán:

```text
trusted_session.project_id = P

code_search
  -> SearchRequest { project_id: P, ... }

code_read
  -> ReadCodeRequest { project_id: P, ... }
```

`project_id` có thể tồn tại trong request nội bộ của domain layer, nhưng không được expose như quyền do caller điều khiển.

### 3.3. Giữ search result là evidence, không phải authorization

Search result có thể chứa:

```json
{
  "project_id": 10,
  "path": "src/modules/projects/model.rs",
  "start_line": 6,
  "end_line": 21,
  "sha256": "sha256:..."
}
```

Khi handoff sang `code_read`, adapter phải:

```text
lấy project từ trusted session
lấy path/line/checksum từ search evidence
không lấy project quyền truy cập từ JSON result hoặc caller argument
```

Nếu evidence có project scope khác trusted session:

```text
project_context_mismatch
```

Nếu session chưa bind:

```text
project_context_required
```

## 4. Session/process contract

Ưu tiên gọi hai tool trong cùng một project-bound MCP process/session:

```text
start mcp-server --project-id P
initialize
notifications/initialized
tools/list
code_search
code_read
shutdown/EOF
```

Không tạo session mới hoặc unbound session giữa `code_search` và `code_read`.

Nếu host bắt buộc tách hai process/session, không truyền `project_id` tự do. Dùng server-issued capability/evidence token có binding tối thiểu:

```text
project_id
normalized path
start_line/end_line
sha256
session binding
expiry hoặc index revision
```

Token phải được server xác minh và không được forge từ tool arguments.

## 5. Vị trí nên sửa

Kiểm tra theo thứ tự:

```text
1. MCP host/tool bridge tạo session
2. adapter dispatch tools/call
3. context propagation giữa code_search và code_read
4. process restart/session recreation logic
5. MCP stdio/daemon bridge adapter nếu có
```

Không bắt đầu sửa tại:

```text
FileService
CodeCache
path normalization
checksum calculation
```

Các boundary trên chỉ nên được thay đổi nếu regression test chứng minh lỗi độc lập ở đó.

## 6. Regression tests bắt buộc

### 6.1. Same-session handoff

```text
1. Tạo project P.
2. Khởi động MCP binary với trusted project P.
3. initialize và tools/list.
4. Gọi code_search.
5. Lấy path/start_line/end_line/sha256 từ result.
6. Gọi code_read trong cùng session.
7. Assert response.project_id == P.
8. Assert stale_against_expected == false.
9. Assert truncated == false nếu excerpt nằm trong bound.
10. Assert content đúng marker.
```

### 6.2. Cache hit trong cùng session

```text
1. Gọi code_read lần đầu với cùng metadata -> cold miss.
2. Gọi lại cùng request trong cùng trusted session -> hit.
3. Đọc stats/hit counter nếu bridge contract expose stats.
4. Assert content và checksum không đổi.
```

Nếu MCP stdio không expose stats, kiểm tra hit/miss bằng test hook/daemon stats hoặc targeted cache test; không suy luận cache hit chỉ vì hai response giống nhau.

### 6.3. Unbound session

```text
code_search -> project_context_required
code_read   -> project_context_required
```

Không được chọn project bằng `arguments.project_id`.

### 6.4. Caller override

```text
trusted session P
arguments có project_id = Q
-> project_context_mismatch
```

Giữ rejection ngay cả khi Q trùng P nếu public schema cấm caller field.

### 6.5. Cross-project isolation

```text
P1 và P2 có cùng relative path nhưng content marker khác nhau
session P1 không được đọc content/cache của P2
CodeCache key vẫn là:
(project_id, normalized_relative_path)
```

Assert project id, content marker, checksum và counters.

### 6.6. Stale checksum

```text
search checksum H1
file thay đổi thành H2
code_read(expected_sha256 = H1)
-> stale_against_expected = true hoặc lỗi theo contract
```

Context repair không được làm mất stale/checksum guard.

## 7. Definition of Done

```text
1. MCP trusted session bind được project P.
2. code_search và code_read dùng cùng P.
3. Same-session handoff PASS qua binary/process thật.
4. Unbound session bị từ chối an toàn.
5. Caller project override vẫn bị từ chối.
6. Cross-project content/cache isolation PASS.
7. Checksum stale semantics PASS.
8. Cache hit được chứng minh bằng stats/counter hoặc test evidence trực tiếp.
9. FileService vẫn là filesystem boundary.
10. Không leak source, credential hoặc absolute root không cần thiết.
```

## 8. Validation commands

Sau khi coder triển khai:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_benchmark --no-fail-fast -- --nocapture --test-threads=1
cargo test --lib mcp::server --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read_daemon_process --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Báo riêng:

```text
passed
failed
ignored
warnings
exit status
```

## 9. Evidence classification

Cho tới khi chạy lại sau implementation:

```text
repair design: PASS
production implementation: NOT VERIFIED
same-session code_search -> code_read: NOT VERIFIED
cache hit: NOT VERIFIED
project isolation: phải chạy regression
remote CI: NOT VERIFIED
production rollout: NOT VERIFIED
```

Sau khi test pass, chỉ claim trong đúng scope:

```text
MCP stdio local handoff: PASS
CodeCache local hit/miss: PASS
production/remote CI/SLO: không tự suy ra
```
