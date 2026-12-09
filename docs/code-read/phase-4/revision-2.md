# Code Read Phase 4 — Revision 2: Review SourceWatcher/cache integration

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-4/revision-1.md`  
> Trạng thái: **IMPLEMENTATION REVIEW — CACHE INTEGRATION ĐÃ PASS Ở TARGETED SCOPE**

## 1. Kết luận từ report

Phase 4 Revision 1 đã kết nối project worker watcher với `CodeCache` theo cached-only policy:

```text
create/modify + cached key -> FileService fingerprint/read -> full atomic replace
create/modify + uncached key -> skip cache preload
delete -> evict exact (project_id, normalized path) key, idempotently
refresh failure/missing/excluded/capacity rejection -> evict, never stale fallback
```

Report xác nhận:

```text
WorkerContext owns one Arc<CodeCache> per worker process
watcher events remain project-relative
FileService policies remain in the event path
raw absolute path is not used as cache key
cache events do not claim parser/index/graph publication
```

Targeted evidence:

```text
cargo check --all-targets                 PASS (existing warnings only)
cargo fmt --check                         PASS
cargo test --lib code_read ...            PASS — 10 passed, 0 failed, 0 ignored
cargo test --test code_read ...           PASS — 8 passed, 0 failed, 0 ignored
git diff --check                          PASS
```

Phase 4 cache integration hiện PASS ở targeted scope. Rename vẫn conservative vì watcher event contract hiện không expose old/new identity riêng. Không được claim rename update đầy đủ khi chưa có evidence identity contract.

## 2. Acceptance boundary phải giữ nguyên

```text
Phase 4 cache update/eviction: PASS (targeted local evidence)
modify/create cached-only refresh: IMPLEMENTED
uncached preload: NOT performed by policy
delete eviction: IMPLEMENTED/idempotent
refresh failure: evict/no stale fallback
rename: conservative remove/refresh behavior; full old/new identity NOT OPENED
MCP/HTTP/daemon: NOT OPENED
indexing/graph publication: NOT CLAIMED
full repository: FAIL/PARTIAL
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

Các failure `mcp_http_isolation` và `skills_api` vẫn là unrelated. Ignored tests vẫn tách riêng và không được tính là Phase 4 PASS.

## 3. Hướng dẫn review/code Revision 2

### 3.1. Giữ cached-only semantics

Không biến watcher thành preload engine. Behavior phải tiếp tục là:

```text
cached key + create/modify -> refresh entry
uncached key + create/modify -> skip cache preload
cached key + delete -> evict
```

Nếu thêm preload, đó là thay đổi policy cần capacity contract, metrics và test riêng; không tự thêm trong Revision 2.

### 3.2. Kiểm tra project/path isolation

Mọi event phải resolve thành:

```text
(project_id, normalized_relative_path)
```

Review các scenario:

```text
project A/src/lib.rs modify không thay đổi project B/src/lib.rs
project A delete không evict cùng path của project B
traversal/absolute path không tạo cache key hợp lệ
excluded path không trả cached source cũ
```

Không dùng basename, absolute path hoặc path similarity để định danh entry. FileService vẫn là boundary cho path confinement, exclusion, fingerprint và source read.

### 3.3. Refresh phải là full atomic replacement

Modify/create cached entry phải giữ flow:

```text
watcher event
  -> project/path normalize
  -> FileService fingerprint/read
  -> full bounded content
  -> Phase 1 validation
  -> checksum/line metadata/freshness metadata
  -> atomic cache replace
```

Không insert partial content. Không giữ cache mutex qua async FileService read. Nếu refresh fail vì missing, excluded, oversized hoặc capacity rejection:

```text
-> không giữ entry stale như current
-> evict/invalidate theo policy hiện tại
-> accounting không được sai
-> error/metric phải bounded
```

### 3.4. Delete phải idempotent

Kiểm tra delete nhiều lần và delete entry không tồn tại:

```text
delete existing -> remove exact key, subtract accounting once
delete again    -> no panic, no negative accounting
```

Snapshot `Arc` đang được request dùng phải vẫn đọc được sau eviction. Delete project A không được tác động project B.

### 3.5. Rename limitation phải ghi rõ

Report hiện nói watcher contract không expose separate old/new identity. Vì vậy giữ behavior conservative:

```text
remove/refresh an event identity safely
không claim old -> new migration
không chuyển nguyên entry chỉ vì path gần giống
```

Không mở rộng rename handling bằng cách suy đoán `previous_path` từ filename hoặc event ordering không có evidence. Nếu muốn hỗ trợ đầy đủ rename, revision riêng phải chốt:

```text
old_path
new_path
project_id
sequence/generation
event ordering
failure policy
```

Sau đó mới test evict old key và xử lý new key qua FileService.

### 3.6. Event ordering và stale refresh

Nếu worker watcher có sequence/generation, review phải xác minh event cũ không overwrite refresh mới. Nếu event contract chưa có ordering, policy conservative là remove/refresh an toàn, không giữ content không chắc chắn.

Test deterministic nên dùng barrier/channel hoặc test seam, không chỉ `sleep`:

```text
refresh A bị trì hoãn
refresh B commit trước
refresh A hoàn tất sau
assert entry không quay lại A
```

Chỉ thêm generation/CAS/singleflight khi có reproduction correctness cụ thể; không thêm complexity chỉ để hoàn thiện checklist.

### 3.7. Giữ Phase 3 metadata

Watcher refresh không được làm entry “vĩnh viễn” hoặc bỏ qua freshness:

```text
inserted_at/expires_at theo Phase 3 clock/TTL
source_fingerprint từ FileService
sha256/line_offsets từ full content
accounted_bytes theo Phase 2
LRU access/update semantics
```

Read path vẫn kiểm tra TTL/fingerprint sau watcher update. Watcher event không thay thế read-time freshness check.

### 3.8. Lifecycle và error handling

Report mới chứng minh cache integration trong worker process, chưa chứng minh cross-process bridge. Không mở daemon behavior trong Revision 2.

Review phải giữ error semantics:

```text
watcher backend/refresh failure không silent success
shutdown không dùng cache sau owner drop
không spawn detached task không thể test/cancel
```

Nếu lifecycle ownership chưa có evidence, ghi rõ limitation thay vì claim production watcher SLO.

## 4. Tests và validation

### 4.1. Targeted tests nếu có code change

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu thay đổi chạm worker watcher:

```bash
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
```

Nếu chạm search/index handoff, chạy targeted suites tương ứng. Không bật hoặc xóa `#[ignore]` chỉ để đạt PASS.

### 4.2. Evidence cần tách

Report phải phân biệt:

```text
code_read unit/integration
worker watcher in-process evidence
subprocess/OS watcher evidence nếu có
full all-targets
ignored tests
remote CI
production SLO
```

Current targeted PASS không chứng minh:

```text
full rename identity handling
cross-process cache sharing
index/graph publication
remote CI
production SLO
```

## 5. Security và diagnostics

Không log hoặc trả về:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
absolute project root
unbounded sensitive paths
```

Metrics/event diagnostics chỉ nên dùng:

```text
event kind
bounded byte counts
safe project identifier
reason code
cache hit/skip/update/eviction outcome
```

Watcher event không được trở thành path traversal hoặc cross-project cache access vector.

## 6. Cập nhật report sau Revision 2

### Nếu không phát hiện regression

Thêm section:

```text
## Phase 4 Revision 2 review

Revision 2 reviewed the SourceWatcher/CodeCache integration and found no regression in cached-only refresh, exact project/path eviction, FileService boundaries, Phase 3 freshness metadata or Phase 2 accounting.
Targeted Phase 4 cache integration remains PASS.
Rename handling remains conservative because the current watcher contract does not expose separate old/new identity; full rename migration semantics are NOT OPENED.
Indexing/graph publication, MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

### Nếu có finding và sửa

Ghi chính xác:

```text
finding: file:line + deterministic event sequence
expected/actual behavior
violated invariant
minimal fix
files changed
new/updated tests
commands and exact results
remaining limitation
```

Không sửa historical evidence hoặc đổi unrelated full-suite classification.

## 7. Definition of Done

Revision 2 hoàn tất khi:

```text
1. Cached-only modify/create refresh không preload unbounded uncached files.
2. Modify/create dùng full FileService read và atomic replace.
3. Delete evict đúng exact project/path key và idempotent.
4. Refresh failure không trả stale source và không corrupt accounting.
5. Project isolation, path normalization và FileService boundary được giữ.
6. TTL/fingerprint metadata Phase 3 được cập nhật đúng sau watcher refresh.
7. Snapshot sau eviction vẫn an toàn.
8. Event ordering/duplicate behavior có policy và evidence phù hợp.
9. Rename limitation được ghi rõ; không claim old/new migration khi contract thiếu identity.
10. Watcher lifecycle/error/shutdown claims chỉ ở mức evidence đã có.
11. Không mở MCP, HTTP, daemon hoặc index/graph publication.
12. Targeted/full/ignored/remote evidence được phân biệt.
13. Full repository vẫn giữ FAIL/PARTIAL và không claim production SLO.
```

## 8. Handoff

Sau Revision 2, Phase 4 cache integration có thể được xem là ổn định ở targeted scope. Artifact cần bàn giao:

```text
cached-only modify/create refresh
exact delete eviction
refresh failure/no-stale-fallback policy
Phase 3 TTL/fingerprint integration
project/path isolation
conservative rename limitation
watcher/cache targeted evidence
```

Một revision sau hoặc phase riêng chỉ nên mở full rename identity nếu watcher contract cung cấp old/new path và ordering rõ ràng. Phase 5 mới mở MCP registration; Phase 6 mới mở daemon/bridge cross-process sharing.
