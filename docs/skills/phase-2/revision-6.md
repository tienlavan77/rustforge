# ForgeRust Skills cho Agent — Phase 2 / Revision 6
## Hướng dẫn tiếp theo sau `revision-5-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: giữ nguyên Admin-scoped skill search đã PASS local, chuẩn bị lớp agent discovery/content loading mà không giả lập runtime agent.
>
> Nguồn: `docs/skills/phase-2/revision-5-rp.md`, `docs/skills/phase-2/revision-5.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PASS local domain / DEFERRED runtime agent / READY FOR NEXT IMPLEMENTATION

## 1. Kết luận R5

R5 đã hoàn thiện và nghiệm thu ở phạm vi Admin-scoped local:

```text
Skill search Phase 2 / Revision 5: PASS local Admin-scoped search
Agent contract/domain parity: PASS local
Per-project membership authorization: DEFERRED
Agent runtime integration: DEFERRED
Remote CI: NOT RUN
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_api: 5 passed
skills_agent: 3 passed
skill_search: 2 passed
skills_cli: 3 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
```

Đã xác nhận:

```text
Admin live search isolation
unauthenticated -> 401
non-Admin -> 403
unknown project -> 404
oversized query -> 400
None agent context = global-only
agent IDs/checksums parity với shared domain
path project ID authoritative
```

Không mở rộng claim thành per-project membership hoặc runtime agent integration.

## 2. Mục tiêu R6

R6 có hai phần không được trộn:

```text
A. Agent discovery/content loading contract trong production domain.
B. Runtime agent integration = DEFERRED nếu repository chưa có framework.
```

R6 có thể triển khai một service/tool để agent hoặc adapter sau này lấy:

```text
skill metadata search result
-> load selected skill content/reference theo skill_id + scope + checksum
-> trả bounded, verified SkillDocument
```

Không tự động thực thi nội dung skill và không xem skill content là authorization.

## 3. Không mở lại trong R6

Giữ nguyên:

```text
Admin-only global policy
per-project membership authorization: DEFERRED
runtime agent framework: DEFERRED
```

Không thêm:

```text
MCP
LLM/embedding
cross-language semantic resolver
FULLTEXT speculative
watcher/incremental cache
commit/push/Git capability
```

Nếu product sau này yêu cầu project membership, tạo plan/auth revision riêng; không nhúng vào skill content loading.

## 4. Audit trước khi code

Đọc:

```text
src/modules/tools/skill_search.rs
src/modules/skills/model.rs
src/modules/skills/repository.rs
src/modules/skills/agent.rs
src/modules/skills/handler.rs
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/app_state.rs
tests/skills_agent.rs
tests/skill_search.rs
tests/skills_api.rs
```

Xác định:

```text
skill identity hiện dùng id + scope thế nào;
checksum/source_revision lưu và verify thế nào;
content/reference bounds ở đâu;
repository có trả stale/deleted/invalid hay không;
agent adapter có nhận server-bound project context hay không.
```

Tuân thủ skill coder:

```text
project scope rõ;
repository query bind scope/id;
service không bypass filesystem/database boundary;
response bounded;
module/function mới có bilingual documentation;
```

## 5. Skill document loading contract

Tạo contract tương đương:

```rust
pub struct SkillLoadRequest {
    pub skill_id: u64,
    pub project_id: Option<u64>,
    pub expected_checksum: String,
    pub expected_revision: Option<String>,
    pub include_references: bool,
    pub reference_limit: u16,
}
```

Response:

```rust
pub struct SkillDocument {
    pub skill_id: u64,
    pub scope: SkillScope,
    pub slug: String,
    pub version: String,
    pub checksum: String,
    pub source_revision: String,
    pub content: String,
    pub references: Vec<SkillReferenceDocument>,
}
```

Load phải:

```text
bind skill_id + project scope;
verify project/global visibility;
require status = active;
verify stored checksum/revision;
recompute checksum nếu source/content contract yêu cầu;
reject expected checksum mismatch;
limit content/reference bytes;
return only requested skill scope;
```

Không load bằng slug/path đơn độc. Không để project A load skill row project B.

## 6. Agent discovery flow

Giữ flow:

```text
agent/server binds project context
-> skill_search::search
-> user/agent selects skill_id
-> skill_load::load with id + scope + expected checksum
-> bounded SkillDocument
```

Agent adapter không được:

```text
tự đổi project_id;
dùng None để đọc mọi project skills;
bỏ qua checksum/revision;
đọc raw database/repository;
fetch file/network tùy ý;
thực thi Markdown như code/authorization.
```

Nếu runtime agent framework chưa có:

```text
implement domain contract + tests;
record runtime integration = DEFERRED;
```

## 7. Reference loading

Mặc định:

```text
search response chỉ trả bounded reference evidence;
load operation mới lấy full reference content theo request;
```

Reference load phải:

```text
thuộc đúng skill_id;
active/valid parent skill;
relative path đã validated;
checksum/revision guard;
reference_limit và byte limit;
không trả reference của skill khác.
```

Không fetch external URL và không follow path ngoài allowed boundary.

## 8. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/skill_load.rs
tests/skills_agent.rs
tests/skill_search.rs
```

### Load identity/scope

```text
global skill load thành công với project context hợp lệ;
project A skill load thành công trong A;
project A skill không load được từ B;
skill ID không tồn tại -> typed not found;
project_id mismatch -> reject;
None chỉ resolve global;
```

### Checksum/revision

```text
expected checksum đúng -> pass;
expected checksum sai -> reject;
revision mismatch -> reject hoặc stale result theo contract;
active checksum mismatch -> không trả current;
stale/deleted/invalid -> reject/skip rõ ràng;
```

### Content/reference bounds

```text
content limit;
reference count limit;
reference bytes limit;
reference thuộc đúng parent;
no path traversal/external fetch;
secret-free output/error.
```

### Agent parity

```text
search result -> load same skill ID/checksum;
agent contract context A không nhận B;
search/load scope fields nhất quán;
runtime status ghi DEFERRED nếu không có framework.
```

Không cần fake runtime agent để claim runtime integration PASS.

## 9. API/CLI loading decision

R6 không bắt buộc mở endpoint/command mới nếu agent runtime chưa có consumer. Nếu expose adapter:

```text
GET /api/projects/{id}/skills/{skill_id}
```

phải giữ auth/path scope và checksum response. CLI cũng chỉ gọi shared loader.

Không tạo endpoint trả toàn bộ skill catalog hoặc content không bounded.

## 10. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
skill load domain
checksum/revision guards
reference bounds
agent contract
runtime agent = DEFERRED
Phase 1/2 regression
passed
failed
ignored
blocked
full local validation
remote CI exact SHA hoặc NOT RUN
```

## 11. Acceptance R6

R6 chỉ PASS local khi:

```text
search result có thể load skill bằng id + scope;
project/global visibility đúng;
checksum/revision guard đúng;
active/stale/deleted/invalid guard đúng;
reference loading bounded và đúng parent;
agent contract parity pass;
không cross-project read;
no secret/path/network leakage;
Phase 1/2 regression pass;
full local validation report trung thực.
```

Trạng thái runtime riêng:

```text
Agent runtime integration: DEFERRED — no runtime framework
```

Nếu loader đã code nhưng checksum/scope tests thiếu:

```text
Skill Phase 2 / Revision 6: PARTIAL
```

Nếu chỉ có design:

```text
Skill Phase 2 / Revision 6: NOT IMPLEMENTED
```

## 12. Handoff

Sau implementation tạo:

```text
docs/skills/phase-2/revision-6-rp.md
```

Revision sau chỉ mở runtime agent integration khi repository có runtime framework hoặc product cung cấp contract rõ. Semantic extensions tiếp tục deferred.
