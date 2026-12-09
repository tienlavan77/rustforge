# Code Read Phase 4 — Revision 3: Final watcher/cache gate và handoff

> Ngày: 2026-12-07  
> Tài liệu đầu vào: `docs/code-read/report.md`, `docs/code-read/phase-4/revision-2.md`  
> Trạng thái: **FINAL REVIEW GUIDANCE — TARGETED WATCHER/CACHE INTEGRATION ĐÃ PASS**

## 1. Kết luận từ report

Phase 4 Revision 2 đã review SourceWatcher/CodeCache integration và không phát hiện regression. Các boundary chính vẫn giữ nguyên:

```text
cached create/modify -> full FileService refresh and atomic replacement
uncached create/modify -> no preload
delete -> exact project/path eviction, idempotent
refresh failure -> eviction/no stale fallback
TTL/fingerprint metadata -> preserved from Phase 3
```

Evidence mới nhất:

```text
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
8 passed, 0 failed, 1 ignored
```

Evidence nền tảng vẫn giữ:

```text
cargo check --all-targets: PASS (existing warnings only)
cargo fmt --check: PASS
cargo test --lib code_read: 10 passed, 0 failed, 0 ignored
cargo test --test code_read: 8 passed, 0 failed, 0 ignored
git diff --check: PASS
```

Phase 4 cache integration đã PASS ở targeted scope. Tuy nhiên:

```text
ignored watcher test: không phải PASS
rename old/new migration: NOT CLAIMED
index/graph publication: NOT CLAIMED
MCP/HTTP/daemon: NOT OPENED
remote CI: NOT VERIFIED
production SLO: NOT CLAIMED
```

## 2. Acceptance boundary phải giữ nguyên

```text
Phase 4 cached update/eviction: PASS (targeted local evidence)
modify/create cached-only refresh: IMPLEMENTED
delete exact eviction: IMPLEMENTED/idempotent
refresh failure/missing/excluded/capacity rejection: evict/no stale fallback
rename: conservative behavior; separate old/new identity NOT OPENED
worker watcher: 8 passed, 1 ignored
full repository: FAIL/PARTIAL
```

Test ignored vẫn cần ghi riêng vì production `code_index_tests` publication stage còn blocked. Không dùng `8 passed` để tuyên bố toàn bộ watcher capability đã PASS.

## 3. Hướng dẫn review/code Revision 3

### 3.1. Đây là final gate, không phải mở rộng scope

Chỉ sửa production code nếu có reproduction deterministic:

```text
file:line
event sequence/project/path
expected vs actual behavior
violated invariant
targeted regression test
```

Không thêm trong Revision 3:

```text
full rename migration
MCP registration
HTTP adapter
daemon/bridge sharing
index/graph publication
background task redesign
```

Các capability này cần phase/revision riêng và evidence riêng.

### 3.2. Giữ cached-only update policy

Invariant phải tiếp tục là:

```text
cached create/modify -> refresh full entry
uncached create/modify -> skip preload
cached delete -> evict exact key
```

Không preload unbounded files khi watcher event đến. Không biến watcher cache maintenance thành indexing hoặc publication.

### 3.3. Giữ exact project/path isolation

Mọi event phải map qua:

```text
(project_id, normalized_relative_path)
```

Final review phải loại trừ:

```text
project A event tác động project B cùng path
traversal/absolute path tạo key hợp lệ
basename/path similarity dùng thay identity
delete A evict B
```

FileService vẫn là boundary cho source, fingerprint, confinement và exclusion. Không raw filesystem shortcut trong watcher/cache.

### 3.4. Giữ atomic refresh và Phase 3 metadata

Refresh phải duy trì:

```text
FileService full bounded read
  -> Phase 1 validation
  -> checksum/line metadata
  -> FileService fingerprint
  -> TTL inserted_at/expires_at
  -> atomic replacement
```

Không giữ cache lock qua `.await`. Không partial entry. Refresh failure hoặc capacity rejection không được trả stale source và không được làm sai accounting.

Read path vẫn kiểm tra TTL/fingerprint sau watcher refresh; event không thay thế read-time freshness.

### 3.5. Delete và snapshot behavior

Delete phải idempotent:

```text
existing key -> evict once and subtract accounting once
missing key  -> no panic/no negative accounting
repeat event -> same final state
```

`Arc` snapshot đang được request sử dụng phải vẫn đọc được sau eviction. Không dùng eviction làm lý do để invalidate snapshot đang sống.

### 3.6. Giữ rõ rename limitation

Current watcher event contract không expose old/new identity riêng. Vì vậy chỉ claim behavior conservative:

```text
remove/refresh safely
no old-to-new cache migration claim
no content transfer based on path similarity
```

Không suy đoán `previous_path`, sequence hoặc generation. Nếu mở full rename ở revision riêng, bắt buộc chốt:

```text
project_id
old_path
new_path
sequence/generation
event ordering
FileService confirmation
failure policy
```

### 3.7. Event ordering và failure semantics

Nếu event contract không có sequence/generation, không claim stale-event ordering proof. Policy an toàn phải tránh event cũ overwrite content mới; nếu không phân biệt được, conservative eviction/refresh được ưu tiên.

Không silent-success các lỗi:

```text
watcher backend failure
FileService refresh failure
missing/excluded source
oversized/capacity rejection
shutdown/cancellation
```

Không spawn detached task chưa có cancellation/shutdown evidence.

## 4. Tests và validation

### 4.1. Không code change

Có thể dùng evidence hiện tại để đóng final gate; không lặp lại suite chỉ để tăng số PASS. Cập nhật report và giữ ignored test riêng.

### 4.2. Có code change

Chạy tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test code_read --no-fail-fast -- --nocapture --test-threads=1
cargo test --test worker_watcher --no-fail-fast -- --nocapture --test-threads=1
git diff --check
```

Nếu chạm search/index handoff, chạy targeted suite tương ứng. Không remove `#[ignore]` để làm test xanh.

### 4.3. Evidence classification

Báo riêng:

```text
code_read unit/integration
worker_watcher in-process evidence
ignored watcher test
full all-targets
MCP/HTTP/daemon scope
remote CI
production SLO
```

`worker_watcher: 8 passed, 1 ignored` chỉ chứng minh targeted partial evidence; không phải full watcher PASS.

## 5. Security và diagnostics

Không log/return:

```text
raw source
secret/token/password
DATABASE_URL
Authorization header
absolute project root
unbounded sensitive path
```

Watcher event không được trở thành path traversal hoặc cross-project cache access. Diagnostics chỉ nên chứa event kind, safe project identifier, bounded byte count và reason code.

## 6. Cập nhật report sau Revision 3

### Nếu không có regression

Thêm section:

```text
## Phase 4 Revision 3 final gate

Revision 3 found no correctness regression in cached-only SourceWatcher refresh and exact project/path eviction and made no production-code change.
Targeted Phase 4 cache integration remains PASS.
The worker watcher evidence is partial: 8 passed and 1 ignored; the ignored publication test is not counted as PASS.
Rename remains conservative because separate old/new identity is not available; full rename migration is NOT OPENED.
Index/graph publication, MCP, HTTP, daemon, remote CI and production SLO remain NOT CLAIMED.
Full repository acceptance remains FAIL/PARTIAL due known unrelated failures.
```

### Nếu có finding và sửa

Ghi exact:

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

Không xóa historical evidence hoặc đổi ignored thành PASS.

## 7. Definition of Done

Final gate đạt khi:

```text
1. Cached-only modify/create refresh không preload unbounded files.
2. Full FileService refresh và atomic replacement không tạo partial entry.
3. Delete exact project/path eviction idempotent và không sai accounting.
4. Refresh failure không stale fallback hoặc silent success.
5. Phase 3 TTL/fingerprint metadata được giữ sau watcher update.
6. Project isolation/path normalization/FileService boundary không regression.
7. Rename limitation được ghi rõ; không claim old/new migration.
8. Event ordering/lifecycle claims chỉ ở mức evidence thực tế.
9. Ignored worker watcher test được tách khỏi PASS.
10. Không mở MCP, HTTP, daemon hoặc index/graph publication.
11. Full suite classification vẫn FAIL/PARTIAL.
12. Remote CI và production SLO vẫn NOT VERIFIED/NOT CLAIMED.
13. Phase 4 artifact ổn định để handoff sang phase tiếp theo.
```

## 8. Handoff

Phase 4 bàn giao:

```text
cached-only modify/create refresh
exact delete eviction
refresh failure/no-stale-fallback policy
Phase 3 TTL/fingerprint integration
project/path isolation
conservative rename limitation
worker watcher targeted evidence
known limitation: one ignored publication-stage test
```

Phase 5 mới được mở cho MCP registration/catalog/schema/dispatch. Phase 6 mới mở daemon/bridge cross-process sharing. Full rename identity chỉ mở khi watcher contract cung cấp old/new path và ordering rõ ràng.
