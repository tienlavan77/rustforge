# ForgeRust Skills cho Agent — Phase 2 / Revision 5
## Hướng dẫn chỉnh sửa và nghiệm thu sau `revision-3-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: hoàn thiện evidence còn thiếu của Phase 2 sau live HTTP search ở R3.
>
> Nguồn: `docs/skills/phase-2/revision-3-rp.md`, `docs/skills/phase-2/revision-3.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PARTIAL -> READY FOR IMPLEMENTATION

## 1. Kết luận từ R3

R3 đã triển khai và kiểm thử:

```text
live Axum router integration
real MariaDB role authentication
unauthenticated request -> 401
project A nhận global + project A skill
project B bị loại khỏi project A response
agent adapter contract test
active/checksum guards
project precedence
bounded references
full local all-target validation
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_api: 2 passed
skills_agent: 1 passed
skill_search: 2 passed
skills_cli: 3 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
remote CI: NOT RUN
```

Trạng thái chính xác:

```text
Skill search Phase 2 / Revision 3: PARTIAL local implementation and live evidence
```

Khoảng trống R3 nêu rõ:

```text
repository đang dùng global Admin policy;
chưa có fixture non-admin/project-membership riêng;
agent adapter mới là contract-level vì chưa có runtime agent framework.
```

Không claim Phase 2 full PASS hoặc remote PASS từ evidence này.

## 2. Mục tiêu R5

R5 cần đóng hoặc phân loại minh bạch các khoảng trống:

```text
A. Hardening Admin-scoped live HTTP search và project isolation.
B. Xác định per-project membership authorization là DEFERRED hay implement thật.
C. Xác định agent runtime integration là DEFERRED hay có framework để implement.
D. Chạy lại full validation sau mọi thay đổi.
```

Không viết lại ranking/search semantics nếu audit không phát hiện lỗi. Không tạo policy giả hoặc runtime agent giả chỉ để biến trạng thái thành PASS.

## 3. Quyết định authorization

### 3.1 Nếu codebase chỉ hỗ trợ Admin toàn cục

Đây là kết quả hợp lệ:

```text
Admin-scoped skill search: PASS local nếu live tests pass
per-project membership authorization: DEFERRED
```

Cần bổ sung evidence:

```text
Admin search project A -> global + A only
Admin không nhận project B khi path là A
unauthenticated -> 401
non-Admin -> 403 nếu auth harness có role này
unknown project -> contract status rõ
```

Không gọi Admin global policy là per-project membership authorization.

### 3.2 Nếu product yêu cầu project membership

Chỉ implement khi codebase đã có authorization model hoặc requirement được chấp thuận. Bắt buộc:

```text
membership bind project_id;
member project A không đọc project B;
non-member bị reject;
Admin behavior không regression;
global skill read policy rõ;
live route dùng production auth/membership path.
```

Không dùng slug, path, repository URL hoặc skill name làm authorization grant.

## 4. Audit production path

Đọc trước khi chỉnh sửa:

```text
src/auth/*
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/modules/skills/handler.rs
src/modules/tools/skill_search.rs
src/modules/skills/agent.rs
src/app_state.rs
src/server/router.rs
tests/skills_api.rs
tests/skills_agent.rs
tests/skill_search.rs
```

Xác định:

```text
middleware authentication/role hiện tại;
project access policy thực tế;
path project ID có authoritative không;
agent context có được server/runtime bind không;
API có endpoint global ingest/search cần policy riêng không.
```

Tuân thủ ForgeRust coder skill:

```text
adapter mỏng;
không thêm SQL/ranking riêng;
project_id bind trong domain/repository;
function/file mới có bilingual documentation;
không bypass FileService hoặc auth boundary.
```

## 5. Live HTTP hardening

Mở rộng `tests/skills_api.rs` bằng production router/test server:

```text
Admin authenticated project A search success;
project A response chỉ gồm global + A;
project B skill không xuất hiện;
path project ID là authoritative;
query/body project ID khác bị reject hoặc bỏ qua theo contract rõ;
unauthenticated -> 401;
non-Admin -> 403 nếu policy/harness hỗ trợ;
unknown project -> 404 hoặc status đã document;
invalid/oversized query -> bounded 4xx;
empty result đúng schema;
stale/deleted/invalid hidden;
checksum/revision/reference evidence đúng;
response/error không có raw SQL hoặc secret.
```

Không chỉ gọi handler trực tiếp nếu mục tiêu là live HTTP evidence. Phải gọi route qua production Axum router/test server.

Nếu non-Admin fixture chưa tồn tại:

```text
ghi DEFERRED/BLOCKED với lý do;
không giả mạo non-Admin bằng Admin;
không claim membership policy PASS.
```

## 6. Agent adapter contract

Repository hiện chưa có runtime agent framework theo R3. Vì vậy:

```text
agent contract/domain adapter: có thể PASS
runtime agent integration: DEFERRED
```

Giữ adapter nhận server-bound context:

```text
agent discover(context project A)
-> SkillSearchRequest { project_id: A }
-> shared skill_search::search
```

Bắt buộc test:

```text
project A nhận global + A;
project A không nhận B;
caller không tự dùng None để đọc toàn bộ project skills;
checksum/revision/scope trả đúng;
response bounded;
```

Không thêm MCP, LLM SDK hoặc embedding chỉ để tạo runtime giả.

## 7. Parity contract

Nếu các adapter đang tồn tại, cùng fixture và cùng catalog revision phải giữ semantics:

```text
shared domain == CLI result IDs/order
shared domain == HTTP result IDs/order
shared domain == agent contract result IDs/order
```

Không bắt buộc text rendering byte-for-byte giống nhau, nhưng phải giống:

```text
visibility
precedence
score/order
matched_fields
checksum/revision
reference bounds
```

## 8. Không thay đổi search semantics đã PASS

Giữ nguyên:

```text
active/checksum guards
project precedence
global-only semantics
bounded query/limit/references
deterministic ranking
project isolation
```

Không thêm trong R5:

```text
embedding
LLM query expansion
cross-language semantic resolver
MCP
FULLTEXT speculative
watcher/incremental search cache
```

## 9. Tests bắt buộc

### HTTP/auth

```text
live Admin search;
unauthenticated rejection;
non-Admin rejection nếu có fixture;
path scope authority;
project isolation;
unknown project;
invalid/bounded query;
stale/deleted/invalid filtering;
secret-free response/error.
```

### Agent

```text
server-bound project context;
project A/B isolation;
None không bypass scope;
response metadata/checksum/revision;
bounded output;
runtime status rõ PASS/DEFERRED.
```

### Regression

```text
skill_search
skills_cli
skills_api
skill_ingest
skill_parser
skill_scanner
skills_metadata
all-targets
```

Không dùng ignored test làm PASS. Không dùng targeted test cũ để claim full validation sau final edit.

## 10. Validation

Sau mọi thay đổi cuối:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
live HTTP evidence
Admin authorization
non-Admin/membership evidence hoặc DEFERRED/BLOCKED
agent contract
agent runtime status
CLI/domain/HTTP parity
passed
failed
ignored
blocked
full local validation
remote CI exact SHA hoặc NOT RUN
```

## 11. Acceptance R5

### Admin-scoped completion

Nếu không implement membership policy, có thể báo:

```text
Skill search Phase 2 / Revision 5: PASS local Admin-scoped search
per-project membership authorization: DEFERRED
agent runtime integration: DEFERRED
remote CI: NOT RUN
```

Điều kiện:

```text
live Admin route pass;
project isolation pass;
path ID authoritative;
unauthenticated/non-Admin behavior được evidence hoặc ghi rõ DEFERRED;
agent contract pass;
full validation sau final edit pass.
```

### Membership completion

Chỉ báo full authorization PASS khi có:

```text
member/non-member live evidence;
Admin regression;
project isolation;
global policy;
full validation.
```

### Blocked/partial

```text
HTTP fixture không chạy -> Authorization evidence: BLOCKED
agent framework chưa có -> runtime agent: DEFERRED
thiếu boundary tests -> Skill search Phase 2 / Revision 5: PARTIAL
```

Không đồng nhất `DEFERRED` runtime agent với lỗi search domain.

## 12. Handoff

Sau khi code/test xong tạo:

```text
docs/skills/phase-2/revision-5-rp.md
```

R5 không mở semantic extensions. Embedding, LLM expansion, MCP và cross-language search vẫn deferred.
