# ForgeRust Skills cho Agent — Phase 2 / Revision 4
## Hướng dẫn hoàn thiện authorization policy và agent contract sau R3

> Ngày: 2026-12-03
>
> Phạm vi: xử lý các giới hạn còn lại sau live HTTP evidence của R3.
>
> Nguồn: `docs/skills/phase-2/revision-3-rp.md`, `docs/skills/phase-2/revision-3.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PARTIAL -> READY FOR IMPLEMENTATION

## 1. Kết luận R3

R3 đã có evidence mạnh:

```text
live Axum router integration: PASS
real MariaDB role authentication: PASS
unauthenticated request -> 401: PASS
project A response gồm global + project A: PASS
project B bị loại khỏi project A response: PASS
agent adapter contract test: PASS
shared search semantics: PASS
full local all-target validation: PASS
remote CI: NOT RUN
```

Trạng thái chính xác:

```text
Skill search Phase 2 / Revision 3: PARTIAL local implementation and live evidence
```

Khoảng trống còn lại:

```text
repository chỉ có global Admin policy;
chưa có fixture authorization riêng cho non-admin/project membership;
agent adapter mới ở contract-level vì chưa có runtime agent framework.
```

Không cần viết lại search ranking hoặc live route nếu audit không phát hiện regression.

## 2. Mục tiêu R4

R4 phải hoàn thiện hoặc phân loại rõ hai vấn đề:

```text
A. Project authorization policy evidence.
B. Agent runtime integration status.
```

R4 không được tạo authorization giả chỉ để làm test pass. Nếu sản phẩm chủ ý chỉ hỗ trợ Admin toàn cục ở giai đoạn này, có thể giữ policy đó và ghi rõ `DEFERRED` cho per-project membership, nhưng phải có acceptance decision minh bạch.

## 3. Audit authorization hiện tại

Đọc:

```text
src/auth/*
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/modules/skills/handler.rs
src/modules/tools/skill_search.rs
src/modules/skills/agent.rs
src/app_state.rs
tests/skills_api.rs
tests/skills_agent.rs
```

Xác định:

```text
Admin global policy đang áp dụng ở đâu;
role/project membership model hiện có hay chưa;
project access query có bind project_id hay không;
route path project ID có authoritative hay không;
agent context được tạo từ server/runtime hay caller input.
```

Không thêm per-project role schema nếu product chưa yêu cầu. Không sửa authentication rộng hơn skill-search scope một cách speculative.

## 4. Authorization decision

Chọn một trong hai kết quả có evidence:

### Option A — Giữ Admin-only hiện tại

Nếu ForgeRust hiện chưa có project-membership authorization:

```text
Admin-only global policy = supported
per-project membership policy = DEFERRED
```

Bổ sung tests:

```text
Admin được search project A;
Admin request path A không trả project B;
unauthenticated -> 401;
non-Admin -> 403 nếu harness hỗ trợ;
path project ID authoritative;
```

Không claim project-member authorization.

### Option B — Implement project membership policy

Chỉ làm nếu codebase đã có model/contract phù hợp hoặc user/product requirement rõ ràng.

Bắt buộc:

```text
caller membership bind project_id;
project A member không đọc project B;
global skill read policy rõ;
non-member reject;
Admin behavior không regression;
live route test qua production auth/membership path.
```

Không dùng skill slug, root path hoặc URL làm authorization grant.

## 5. Agent runtime decision

Repository hiện chưa có runtime agent framework. Không thêm MCP/LLM dependency chỉ để tạo test giả.

R4 có thể ghi:

```text
agent search contract: PASS
runtime agent integration: DEFERRED — framework chưa tồn tại
```

Nếu product cung cấp runtime integration requirement, tạo adapter thật với:

```text
server-bound project context
SkillSearchRequest
shared skill_search::search
bounded response
checksum/revision evidence
```

Agent không được tự gửi `project_id` để cross-read. Runtime hoặc server phải bind context.

## 6. Live HTTP hardening tests

Mở rộng `tests/skills_api.rs`:

```text
unauthenticated -> 401;
non-Admin -> 403 nếu policy tồn tại;
Admin project A -> global + A only;
project A path cannot be overridden by query/body;
unknown project -> 404/contract status;
invalid/oversized query -> 4xx;
stale/deleted/invalid hidden;
response bounded;
no raw DB/secret output;
```

Nếu không có non-Admin fixture do product chỉ có Admin policy:

```text
ghi test là DEFERRED/BLOCKED với lý do cụ thể;
không dùng Admin giả làm non-Admin;
không claim per-project role PASS.
```

## 7. Agent contract tests

Giữ `tests/skills_agent.rs` và assert:

```text
server-bound project A -> global + A;
project B không xuất hiện;
project context bắt buộc;
None không trở thành unrestricted all-project search;
checksum/revision/scope được trả;
response bounded;
```

Nếu chỉ có contract-level adapter:

```text
không gọi runtime agent PASS;
ghi rõ runtime agent integration = DEFERRED.
```

## 8. Không thay đổi search semantics

Giữ nguyên R3 đã verified:

```text
active/checksum guards
project precedence
bounded references
deterministic ranking
shared domain path
```

Không thêm:

```text
embedding
LLM expansion
MCP
cross-language semantic resolver
FULLTEXT speculative
```

## 9. Validation

Sau chỉnh sửa:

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
live HTTP
Admin authorization
non-Admin/project membership nếu có
agent contract
agent runtime
Phase 1 regression
passed
failed
ignored
blocked
local full validation
remote CI exact SHA hoặc NOT RUN
```

## 10. Acceptance R4

### Nếu giữ Admin-only policy

Có thể báo:

```text
Skill search Phase 2 / Revision 4: PASS local Admin-scoped search
per-project membership authorization: DEFERRED
agent runtime integration: DEFERRED
remote CI: NOT RUN
```

Chỉ cần PASS khi các live Admin/path/isolation tests pass và full validation chạy lại.

### Nếu implement project membership

Chỉ báo PASS khi:

```text
member/non-member authorization live evidence pass;
Admin regression pass;
project isolation pass;
agent context binding pass;
full validation pass.
```

### Nếu test environment thiếu

```text
Authorization evidence: BLOCKED
Skill search Phase 2 / Revision 4: PARTIAL/BLOCKED
```

Không đánh đồng `DEFERRED` runtime agent với lỗi của shared search domain.

## 11. Handoff

Sau implementation tạo:

```text
docs/skills/phase-2/revision-4-rp.md
```

Nếu R4 đạt Admin-scoped PASS, bước tiếp theo là đánh giá agent workflow thực tế khi runtime framework được bổ sung. Semantic extensions vẫn deferred.
