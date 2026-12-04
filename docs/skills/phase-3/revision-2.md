# ForgeRust Skills cho Agent — Phase 3 / Revision 2
## Bắt buộc code workflow agent runtime-neutral sau R1 plan-only

> Ngày: 2026-12-03
>
> Nguồn: `docs/skills/phase-3/revision-1-rp.md`, `docs/skills/phase-3/revision-1.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Sửa quyết định R1

R1 đã ghi `PLAN ONLY` vì repository chưa có runtime agent framework. Đây là gate đúng cho các capability sau:

```text
MCP
LLM provider
embedding runtime
external agent session server
```

Nhưng gate đó **không được dùng để từ chối mọi production code**. R2 bắt buộc triển khai một workflow domain/runtime-neutral để runtime tương lai có thể gọi.

Không được:

```text
chỉ audit rồi báo cáo;
chỉ compile code cũ;
tạo fake runtime agent;
thêm MCP/LLM dependency speculative.
```

## 2. Mục tiêu R2

Code production workflow:

```text
AgentSkillContext
-> discover
-> select validated result
-> load by id/scope/checksum/revision
-> bounded SkillDocument
-> SkillUsageEvidence
```

Workflow không phụ thuộc MCP, LLM hoặc một agent vendor cụ thể.

## 3. Files bắt buộc

Tạo hoặc cập nhật:

```text
src/modules/skills/agent_context.rs
src/modules/skills/agent_workflow.rs
src/modules/skills/agent_audit.rs
src/modules/skills/mod.rs
```

Tests:

```text
tests/skills_agent_workflow.rs
tests/skills_agent.rs
```

Có thể tái sử dụng:

```text
src/modules/skills/agent.rs
src/modules/skills/load.rs
src/modules/tools/skill_search.rs
```

Không tạo MCP/LLM module và không thêm migration audit trong R2 nếu chưa có persistence contract. Audit evidence trước mắt là typed return value; database audit là phase riêng.

## 4. Context contract

Định nghĩa context do trusted caller/server tạo:

```rust
pub struct AgentSkillContext {
    pub project_id: Option<u64>,
    pub language: Option<String>,
    pub task: Option<String>,
    pub authorization_scope: String,
    pub request_id: String,
}
```

Yêu cầu:

```text
project_id không được lấy từ content không trusted;
project_id = None chỉ global skills;
project_id = Some(N) chỉ global + project N;
authorization_scope không rỗng và bounded;
request_id bounded;
language/task bounded;
```

Không cho workflow nhận arbitrary filesystem path hoặc repository handle từ agent input.

## 5. Workflow contract

Tạo request:

```rust
pub struct AgentSkillWorkflowRequest {
    pub context: AgentSkillContext,
    pub query: String,
    pub limit: u16,
    pub include_references: bool,
    pub reference_limit: u16,
}
```

Tạo result:

```rust
pub struct AgentSkillWorkflowResult {
    pub selected_skill: SkillDocument,
    pub usage: SkillUsageEvidence,
}
```

Workflow method tương đương:

```text
AgentSkillWorkflow::discover_and_load(request)
```

Flow bắt buộc:

```text
validate trusted context/request
-> skill_search::search
-> reject empty result
-> select deterministic top result hoặc explicit selected result
-> verify selected id thuộc search result
-> copy scope/checksum/revision từ result
-> skills::agent::load_selected
-> produce bounded SkillDocument
-> produce non-secret SkillUsageEvidence
```

Không load bằng slug/path đơn độc.

## 6. Selection policy

R2 dùng policy deterministic:

```text
chọn result đầu tiên sau total ordering của skill_search;
không để agent tự truyền skill_id ngoài result set;
không random hoặc phụ thuộc database row order;
```

Nếu product muốn user/agent chọn skill cụ thể sau này, request phải chứa identity đầy đủ:

```text
skill_id
scope
expected_checksum
expected_revision
```

và workflow vẫn xác nhận skill thuộc tập result/authorization scope.

## 7. Audit evidence contract

Không cần ghi database ở R2. Trả typed evidence:

```rust
pub struct SkillUsageEvidence {
    pub skill_id: u64,
    pub project_id: Option<u64>,
    pub slug: String,
    pub version: String,
    pub checksum: String,
    pub source_revision: String,
    pub matched_fields: Vec<String>,
    pub reference_count: u16,
    pub request_id: String,
}
```

Không chứa:

```text
credential/token/private key
raw environment
full skill content
full reference content
```

Nếu sau này cần durable audit, tạo migration/contract riêng; không tự thêm audit schema trong R2.

## 8. Error and stale behavior

Typed errors tối thiểu:

```text
InvalidAgentContext
InvalidAgentRequest
NoMatchingSkill
SelectedSkillNotInResultSet
SkillScopeMismatch
SkillChecksumMismatch
SkillRevisionMismatch
SkillNotActive
SkillContentLimitExceeded
SkillReferenceLimitExceeded
```

Catalog thay đổi giữa search và load:

```text
trả stale/checksum/revision error;
không trả content dưới evidence cũ;
không tự bỏ guard;
caller có thể search lại theo policy riêng.
```

Không nuốt lỗi thành `NoMatchingSkill` nếu nguyên nhân là scope/checksum/database.

## 9. Authorization boundary

R2 dùng authorization scope đã được server/context bind:

```text
Admin policy hiện tại được truyền vào context;
workflow không tự cấp quyền;
project A không load project B;
None không biến thành unrestricted all-project;
```

Per-project membership vẫn `DEFERRED` vì chưa có contract/schema, nhưng workflow code phải giữ boundary để sau này thay policy.

## 10. Tests bắt buộc

`tests/skills_agent_workflow.rs` phải gọi production workflow:

```text
project A + matching skill -> discover/load success;
None context -> global skill only;
project A -> global + A, never B;
selected result has matching id/scope/checksum/revision;
empty result -> NoMatchingSkill;
selected skill outside result set -> reject;
checksum mutation between search/load -> mismatch;
revision mutation between search/load -> mismatch;
stale/deleted/invalid -> reject;
reference limits enforced;
content limit enforced;
usage evidence contains checksum/revision and no secret;
request/project scope cannot be overridden by untrusted input;
```

Regression:

```text
skill_search
skill_load
skills_agent
skills_api
skills_cli
skill_ingest
skill_parser
skill_scanner
skills_metadata
```

Không tạo test gọi một fake agent rồi claim runtime integration. Đây là test production workflow domain.

## 11. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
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
workflow production tests
scope/authorization tests
stale/checksum/revision tests
content/reference bounds
regression
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
runtime framework external integration = NOT IMPLEMENTED/DEFERRED
```

## 12. Acceptance R2

R2 PASS local khi:

```text
workflow production code tồn tại;
context binding được enforce;
discover -> select -> load chạy thật;
selected result identity được verify;
checksum/revision/scope guards pass;
content/reference limits pass;
usage evidence secret-free;
project isolation pass;
R1/R2 Phase 2 regression pass;
full local validation pass.
```

Trạng thái riêng:

```text
Runtime-neutral workflow: PASS local
External runtime agent integration: DEFERRED — framework chưa có
MCP/LLM/embedding: NOT IMPLEMENTED
```

## 13. Handoff

Sau khi Codex thực sự code/test, tạo:

```text
docs/skills/phase-3/revision-2-rp.md
```

Chỉ report `PLAN ONLY` nếu R2 chưa code. Không dùng việc thiếu framework ngoài để biện minh cho việc không triển khai workflow domain-neutral này.
