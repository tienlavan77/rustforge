# ForgeRust Skills cho Agent — Phase 2 / Revision 3
## Hướng dẫn hoàn thiện authorization và live HTTP evidence sau R2

> Ngày: 2026-12-03
>
> Phạm vi: đóng khoảng trống R2 về project-specific authorization policy và live HTTP skill fixture.
>
> Nguồn: `docs/skills/phase-2/revision-2-rp.md`, `docs/skills/phase-2/revision-2.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PARTIAL -> READY FOR IMPLEMENTATION

## 1. Kết luận Revision 2

R2 đã triển khai và test:

```text
shared skill search domain
forgerust skills search CLI
GET /api/projects/{id}/skills/search
agent-facing skills::agent::discover
active/stale/deleted/invalid/checksum guards
project precedence/global-only visibility
bounded filters/deterministic ranking
full local all-target validation
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_search: 2 passed
skills_cli: 3 passed
skills_api: 1 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
remote CI: NOT RUN
```

R2 vẫn là:

```text
Skill search Phase 2 / Revision 2: PARTIAL local implementation and validation
```

Khoảng trống duy nhất được report nêu rõ:

```text
HTTP routes đang dùng authenticated Admin policy hiện tại;
project-specific role policy chưa có evidence độc lập;
full live HTTP skill fixture chưa được evidence độc lập.
```

Không hạ thấp local search/CLI/domain evidence và không mở rộng thành remote PASS.

## 2. Mục tiêu R3

R3 cần chứng minh bằng live HTTP integration path:

```text
authenticated caller
-> project-specific authorization
-> GET /api/projects/{id}/skills/search
-> shared SkillSearchRequest/domain
-> chỉ trả global + project được phép
```

Đồng thời kiểm tra global skill management policy cho endpoint ingest nếu endpoint đó vẫn được expose trong cùng app.

R3 không cần thêm ranking/search semantics mới nếu audit xác nhận R2 đúng. Không copy SQL hoặc tạo search implementation thứ hai.

## 3. Audit trước khi code

Đọc:

```text
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/modules/skills/handler.rs
src/modules/tools/skill_search.rs
src/modules/skills/agent.rs
src/app_state.rs
src/server/router.rs
src/auth/*
tests/skills_api.rs
tests/skill_search.rs
tests/skill_ingest.rs
```

Xác định convention authorization hiện tại:

```text
authenticate_with_app_state
require_role("Admin")
project lookup/access policy nếu đã có
```

Không tự tạo policy mâu thuẫn với authorization service hiện tại. Nếu hệ thống hiện chỉ có Admin toàn cục, phải ghi rõ đó là policy hiện hành và bổ sung test chứng minh project path không cho cross-project access.

## 4. Live HTTP fixture

Tạo hoặc mở rộng test integration dùng server/router production:

```text
project A fixture
project B fixture
global skill fixture
project A skill fixture
project B skill fixture
authorized Admin/auth context
unauthorized/non-admin context nếu test harness hỗ trợ
```

Gọi route thật:

```text
GET /api/projects/{project_a_id}/skills/search?query=...
```

Không chỉ gọi handler function trực tiếp nếu mục tiêu là live HTTP evidence. Có thể dùng test server/axum router fixture theo convention hiện tại.

Assertions:

```text
project A nhận global + project A skill;
project A không nhận project B skill;
project B nhận global + project B skill;
project override precedence giữ nguyên;
response schema đúng;
checksum/revision/reference evidence đúng;
stale/deleted/invalid không xuất hiện;
```

## 5. Authorization contract

### 5.1 Search route

Path project ID là authoritative:

```text
/api/projects/{id}/skills/search
```

Không nhận project ID khác từ query/body để override.

Bắt buộc:

```text
unauthenticated -> 401 hoặc contract tương đương;
unauthorized project -> 403 hoặc 404 theo policy hiện tại;
project A caller không đọc project B;
Admin/global role không tự bỏ qua project data-scope guard;
```

Nếu hiện tại mọi route Admin đều được phép xem mọi project, phải ghi rõ policy và test rằng domain vẫn chỉ search global + path project, không dùng caller-supplied project ID khác.

### 5.2 Global ingest/search policy

Nếu global skill `POST/PUT` route tồn tại:

```text
chỉ global-skill admin/policy được phép;
project user không tự sửa global skill;
request scope/path conflict bị reject trước ingest;
```

Global search nếu có endpoint riêng phải có policy rõ; không để `project_id=None` trở thành bypass.

## 6. Agent adapter verification

Agent adapter phải nhận project context do server/runtime bind:

```text
agent discover(project_context = A)
-> SkillSearchRequest { project_id: A }
```

Không tin `project_id` tùy ý từ nội dung agent request.

Test:

```text
agent A nhận global + A skill;
agent A không nhận B skill;
agent cannot use None để đọc mọi project skill;
result parity với shared domain/HTTP route;
```

Nếu chưa có runtime agent framework, ghi agent adapter contract là `PASS unit/domain` hoặc `DEFERRED runtime`, không giả lập live agent platform.

## 7. API response/error safety

Kiểm tra live response:

```text
bounded results/references;
no raw SQL/connection string;
no secret/token/private key;
checksum/revision/scope present;
error status deterministic;
timeout/bounds preserved.
```

Không log full skill content. Query logging dùng fingerprint nếu convention HTTP yêu cầu.

## 8. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/skills_api.rs
tests/skill_search.rs
tests/skills_agent.rs nếu cần
```

### Live HTTP

```text
Admin/authenticated project A search success;
project A không đọc B;
unauthenticated reject;
unauthorized/non-admin reject theo policy;
path project ID authoritative;
invalid/oversized query reject;
empty result;
stale/deleted/invalid hidden;
response bounded/secret-free;
```

### Global policy

```text
global ingest authorized success;
non-global-authorized caller reject;
project scope không overwrite global;
```

### Parity

```text
same fixture + same request:
domain IDs/order == CLI semantic result == HTTP semantic result == agent result;
```

Không cần so byte-for-byte text rendering, nhưng domain fields phải giống.

## 9. Validation

Sau final changes:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
live HTTP evidence
authorization evidence
agent adapter evidence
search/CLI parity
Phase 1 regression
passed
failed
ignored
blocked
full local validation
remote CI exact SHA hoặc NOT RUN
```

Không dùng test handler/unit cũ để claim live HTTP integration.

## 10. Security gates

Must fix:

```text
HTTP path project ID bị override;
Admin/auth context bị bypass;
project A trả project B skill;
agent tự chọn project context để cross-read;
global scope bị sửa bởi unauthorized project caller;
raw SQL/secret trong response;
full content không bounded;
```

## 11. Acceptance R3

R3 chỉ PASS khi:

```text
live HTTP route được test qua production router;
project-specific authorization policy có evidence;
project isolation có live response evidence;
global policy được test nếu endpoint tồn tại;
agent context binding pass hoặc rõ ràng DEFERRED runtime;
CLI/HTTP/domain/agent semantic parity pass;
R1/R2 regression pass;
full local validation sau final edit pass.
```

Nếu HTTP integration vẫn chưa chạy được nhưng domain/CLI vẫn đúng:

```text
Skill search Phase 2 / Revision 3: PARTIAL
```

Nếu test environment không thể tạo auth/server fixture:

```text
HTTP authorization evidence: BLOCKED
Skill search Phase 2 / Revision 3: PARTIAL/BLOCKED
```

Không claim Phase 2 full PASS chỉ từ local domain tests.

## 12. Handoff

Sau implementation tạo:

```text
docs/skills/phase-2/revision-3-rp.md
```

Nếu R3 PASS, bước kế tiếp mới đánh giá agent workflow integration và skill content/reference loading. Embedding, LLM expansion, MCP và cross-language semantic search vẫn deferred.
