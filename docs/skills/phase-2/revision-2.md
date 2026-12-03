# ForgeRust Skills cho Agent — Phase 2 / Revision 2
## Hướng dẫn chỉnh sửa sau `phase-2/revision-1-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: hoàn thiện evidence và mở adapter search sau shared skill search domain R1.
>
> Nguồn: `docs/skills/phase-2/revision-1-rp.md`, `docs/skills/phase-2/revision-1.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PARTIAL -> READY FOR IMPLEMENTATION

## 1. Kết luận Revision 1

R1 đã triển khai shared domain:

```text
SkillSearchRequest
bounded validation
SkillSearchResponse
global-only visibility
global + project visibility
explicit bound project IDs
deterministic matching/ranking
project override precedence
checksum/status guards
bounded reference evidence
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_search: 1 passed
remote CI: NOT RUN
```

Trạng thái chính xác:

```text
Skill search Phase 2 / Revision 1: PARTIAL local domain implementation
```

Không claim PASS vì còn:

```text
CLI search adapter chưa triển khai
HTTP search adapter chưa triển khai
agent-facing adapter chưa triển khai
stale/deleted/invalid fixture coverage còn thiếu
full all-target execution sau final search edit chưa chạy
```

## 2. Mục tiêu Revision 2

R2 có hai nhóm công việc:

```text
A. Bổ sung lifecycle/checksum fixture và full validation.
B. Thêm CLI/HTTP/agent-facing adapters dùng chung domain search.
```

Không viết SQL/ranking riêng trong adapter.

## 3. Audit trước khi sửa

Đọc production path:

```text
src/modules/tools/skill_search.rs
src/modules/tools/mod.rs
src/modules/skills/model.rs
src/modules/skills/repository.rs
src/modules/skills/ingest.rs
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/skills.rs
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/server/router.rs
src/app_state.rs
```

Đọc tests/report:

```text
tests/skill_search.rs
tests/skill_ingest.rs
tests/skills_cli.rs
tests/skills_api.rs
docs/skills/phase-2/revision-1-rp.md
```

Tuân thủ ForgeRust coder skill:

```text
adapter mỏng;
shared domain là source of truth;
project scope bind rõ;
module/function mới có bilingual documentation;
không bypass authentication/authorization;
không trả stale/deleted/invalid như current.
```

## 4. Lifecycle và checksum tests cần bổ sung

Mở rộng `tests/skill_search.rs` bằng production ingest/repository path:

```text
active skill được trả;
stale skill không được trả;
deleted skill không được trả;
invalid skill không được trả;
checksum mismatch không được trả như active;
source_revision mismatch xử lý theo contract;
reference chỉ trả khi parent skill active;
project delete không để project skill xuất hiện;
global vẫn visible sau project delete;
```

Không seed acceptance chỉ bằng direct SQL nếu có thể dùng ingest service. Nếu phải seed trạng thái stale/deleted/invalid, helper phải nằm trong approved repository/test fixture boundary và vẫn gọi production search domain.

Assertions phải kiểm tra:

```text
status
checksum
source_revision
scope/project_id
reference count/content bounds
```

## 5. CLI search adapter

### 5.1 Command contract

Thêm command theo convention hiện tại, ví dụ:

```bash
forgerust project skills search \
  --project-id 42 \
  --query "worker transaction retry" \
  --language rust \
  --task code \
  --limit 5 \
  --json
```

Nếu current project resolution đã có convention, hỗ trợ current registered project nhưng không cho path/project ID override unauthorized scope.

Global-only search phải có option explicit:

```text
--scope global
```

Không dùng `--project-id none` mơ hồ.

### 5.2 CLI flow

```text
parse args
-> resolve project/authorization context
-> build SkillSearchRequest
-> call tools::skill_search::search
-> render text/JSON
```

Không thêm:

```text
SQL trong CLI
ranking riêng
filter semantics riêng
project visibility riêng
```

### 5.3 CLI tests

```text
parser query/language/task/limit/json;
global-only scope;
project visible scope;
project M không trả khi query project N;
output field/order stable;
invalid bounds reject;
empty result;
search domain error map rõ;
secret-free output.
```

## 6. HTTP search adapter

### 6.1 Endpoint

Thêm route theo convention projects:

```text
GET /api/projects/{id}/skills/search
```

Query params:

```text
query
language
task
limit
```

Path project ID là authoritative. Không nhận project ID khác trong query để override.

Nếu cần global-only endpoint, tách policy rõ ràng, ví dụ:

```text
GET /api/skills/search?scope=global
```

Không cho caller dùng `project_id=None` để bypass project authorization.

### 6.2 Handler flow

```text
authenticate
-> require project access/role
-> parse path/query
-> build SkillSearchRequest { project_id: Some(path_id) }
-> call shared skill_search::search
-> map SearchResponse
```

Handler không thêm SQL, ranking hoặc duplicate filtering.

Giữ timeout/bounded query theo convention HTTP hiện tại. Log fingerprint nếu cần, không log raw content/query nhạy cảm.

### 6.3 HTTP tests

```text
authorized project search success;
unauthorized project reject;
project A không đọc project B;
path/query scope mismatch reject;
invalid/oversized params reject;
empty result;
response parity với shared domain/CLI;
stale/deleted/invalid không xuất hiện;
secret-free response/error;
timeout/error mapping rõ.
```

## 7. Agent-facing adapter

Không cho agent gọi repository hoặc SQL trực tiếp. Tạo adapter/tool mỏng dùng cùng request/response:

```text
agent skill discovery request
-> SkillSearchRequest
-> tools::skill_search::search
-> SkillSearchResponse
```

Agent input tối thiểu:

```text
project context
query/task
language
limit
```

Project context phải được server/runtime bind, không tin `project_id` do agent tự chọn để đọc project khác.

Agent output nên trả:

```text
skill identity
scope
checksum/revision
matched fields
bounded references
```

Không tự động thực thi nội dung skill như code hoặc authorization. Skill là instruction data có nguồn.

Nếu chưa có agent tool framework trong repository, chỉ tạo domain-facing adapter contract/test stub; không thêm MCP/LLM dependency trong R2.

## 8. CLI/HTTP/agent parity

Cùng request và cùng catalog revision phải có semantics giống nhau:

```text
same visibility
same precedence
same score/order
same bounds
same active/checksum guards
```

Không nhất thiết byte-for-byte output giống nhau, nhưng các domain fields phải tương đương.

Test parity nên so sánh:

```text
skill IDs theo thứ tự
scope/project_id
score
matched_fields
checksum/revision
```

## 9. Full validation

Sau final changes chạy:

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
search domain
lifecycle/checksum
CLI
HTTP
agent adapter
Phase 1 regression
passed
failed
ignored
blocked
full local validation sau final edit
remote CI exact SHA hoặc NOT RUN
```

Không dùng targeted R1 evidence cũ để claim full validation sau R2 changes.

## 10. Security gates

Must fix:

```text
CLI/HTTP adapter bypass shared search domain;
HTTP path project ID bị query/body override;
agent tự chọn project_id để cross-read;
stale/deleted/invalid trả như active;
checksum guard bị bypass;
raw skill content/secret trong output;
unbounded limit/query/reference;
SQL/ranking riêng trong adapter;
```

## 11. Acceptance R2

R2 chỉ PASS khi:

```text
lifecycle/checksum fixture coverage pass;
CLI production adapter pass;
HTTP production adapter/auth scope pass;
agent-facing contract/adapter pass hoặc được ghi DEFERRED nếu framework chưa có;
CLI/HTTP/agent parity pass;
R1 domain/regression pass;
full all-target validation sau final change pass;
```

Nếu shared domain vẫn đúng nhưng adapter/lifecycle evidence thiếu:

```text
Skill search Phase 2 / Revision 2: PARTIAL
```

Nếu môi trường API/agent bị thiếu:

```text
agent adapter: DEFERRED/BLOCKED
Skill search Phase 2 / Revision 2: PARTIAL
```

Không claim toàn bộ Phase 2 PASS chỉ vì skill_search unit test pass.

## 12. Handoff

Sau implementation tạo:

```text
docs/skills/phase-2/revision-2-rp.md
```

Nếu R2 PASS, phase kế tiếp mới đánh giá:

```text
agent workflow integration
skill content/reference loading
skill revision cache/invalidation
benchmark/query-plan
```

Embedding, LLM expansion, MCP và semantic cross-language vẫn deferred.
