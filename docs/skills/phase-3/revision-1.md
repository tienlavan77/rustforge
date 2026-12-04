# ForgeRust Skills cho Agent — Phase 3 / Revision 1
## Kế hoạch tích hợp agent workflow và skill runtime

> Ngày: 2026-12-03
>
> Nguồn đã nghiệm thu: `docs/skills/phase-2/revision-10-rp.md`
>
> Trạng thái: PLAN / NOT IMPLEMENTED

## 1. Tiền đề

Phase 2 / R10 đã PASS ở phạm vi remote exact SHA:

```text
Skill catalog/search/load: PASS
Search -> select -> load: PASS
Global/project scope isolation: PASS
Checksum/revision guards: PASS
Agent discovery domain contract: PASS
Local validation: PASS
Remote CI: PASS
```

Exact evidence:

```text
commit: a6d62bc33764416bd6cb9dcc59c0254eb97d7992
workflow: 47138131379
MariaDB readiness: PASS
```

Các phần chưa triển khai và được mở thành Phase 3:

```text
runtime agent integration
agent tool authorization/context binding
skill content loading trong workflow agent thật
per-project membership authorization nếu có product requirement
```

Không coi Phase 3 là phần đã PASS chỉ vì domain adapter R10 đã PASS.

## 2. Mục tiêu Phase 3

Tích hợp skill discovery vào workflow agent thực tế:

```text
agent task bắt đầu
-> runtime bind project context
-> xác định language/task
-> gọi skill discovery
-> chọn skill theo result/checksum/revision
-> load bounded skill content/references
-> agent áp dụng skill khi code/review
-> ghi evidence skill đã dùng
```

Agent phải dùng skill như instruction data có nguồn, không dùng skill content để vượt authorization hoặc policy hệ thống.

## 3. Gate trước khi code

Không bắt đầu runtime implementation nếu chưa xác định:

```text
agent runtime framework hiện dùng là gì;
entrypoint/tool contract ở đâu;
project context được bind từ server/session thế nào;
caller authorization scope;
context/token/content limits;
approval và audit policy;
error/retry behavior;
```

Nếu repository chưa có runtime framework hoặc product chưa chọn framework:

```text
runtime agent integration: DEFERRED
Phase 3: PLAN ONLY
```

Không thêm MCP, LLM SDK hoặc provider dependency chỉ để lấp khoảng trống kiến trúc.

## 4. Phạm vi production đề xuất

### 4.1 Runtime context

Tạo context bất biến do server/runtime tạo:

```text
AgentProjectContext {
    project_id: Option<u64>,
    authorization_scope: bound server scope,
    language: Option<String>,
    task: Option<String>,
    request_id/session_id: bounded identifier,
}
```

Quy tắc:

```text
project_id từ server/session là authoritative;
agent input không được override project scope;
None chỉ có nghĩa global skills;
project A không thể yêu cầu skill project B;
```

### 4.2 Agent skill tool

Expose tool/domain adapter tương đương:

```text
skills.discover
skills.load
```

`skills.discover`:

```text
input: server-bound context + query/language/task/limit
output: bounded skill identities, scores, matched fields, checksum/revision
```

`skills.load`:

```text
input: skill_id + scope + expected checksum/revision + reference limits
output: bounded SkillDocument
```

Cả hai phải gọi shared production domain:

```text
skill discovery -> tools::skill_search::search
skill load -> skills::agent::load_selected
```

Không cho tool gọi SQL/repository trực tiếp.

### 4.3 Selection và consistency

Agent chỉ được load skill thuộc kết quả discover hoặc có identity hợp lệ từ server:

```text
search result
-> selected skill_id/scope/checksum/revision
-> load with evidence
```

Nếu catalog thay đổi giữa hai bước:

```text
checksum/revision mismatch
-> không trả nội dung dưới evidence cũ
-> trả typed stale/conflict
-> agent search lại hoặc dừng theo policy
```

Không tự động chọn skill bằng tên/slug nếu thiếu scope/checksum evidence.

## 5. Authorization policy

### 5.1 Giai đoạn đầu

Giữ policy hiện tại:

```text
global Admin policy
per-project membership authorization: DEFERRED
```

Runtime agent phải kế thừa authorization scope của session/caller, không tự nâng quyền.

### 5.2 Mở per-project membership chỉ khi có requirement

Nếu product yêu cầu member authorization, phải có plan riêng hoặc mở rộng Phase 3 với:

```text
membership model
project_id-bound permission query
Admin override policy
non-member rejection
live integration tests
audit semantics
```

Không dùng skill slug, source path, repository URL hoặc project name làm authorization grant.

## 6. Content và context budget

Skill/reference output phải bounded:

```text
max skills per discovery
max skill content bytes
max references
max reference bytes
max total tool response bytes
max query/task/language length
```

Runtime phải chọn behavior rõ khi vượt limit:

```text
reject
truncate có marker
hoặc yêu cầu agent load từng reference
```

Không silently truncate instruction quan trọng. Nếu truncate, response phải ghi rõ trạng thái và giới hạn.

Không log toàn bộ skill content mặc định.

## 7. Agent workflow contract

Workflow tối thiểu:

```text
1. nhận task + server-bound AgentProjectContext;
2. xác định language/task từ context hoặc request đã validate;
3. discover skill với bounded query;
4. hiển thị/ghi skill candidates và evidence;
5. chọn skill thuộc result set;
6. load skill bằng id/scope/checksum/revision;
7. load references bounded khi cần;
8. áp dụng skill trong code/review;
9. ghi audit evidence skill slug/id/checksum/revision;
10. nếu stale/conflict/authorization error thì dừng hoặc search lại theo policy.
```

Không cho agent:

```text
tự đọc database;
tự đọc arbitrary filesystem path;
tự fetch external skill URL;
tự thay đổi project scope;
tự sửa global skill;
tự coi skill content là system authorization;
tự bỏ checksum/revision guard.
```

## 8. Audit evidence

Mỗi agent task nên ghi non-secret evidence:

```text
request/session identifier
project scope hoặc global scope
skill_id/slug/version
content checksum
source revision
selected references
selection timestamp
result status
```

Không ghi:

```text
credential/token/private key
raw environment
full sensitive skill content
```

Audit record phải project-scoped nếu có project context; global skill use vẫn phải thể hiện scope `global`.

## 9. Files dự kiến

Chỉ tạo sau khi runtime framework được xác định:

```text
src/modules/skills/agent_runtime.rs
src/modules/skills/agent_context.rs
src/modules/skills/agent_policy.rs
src/modules/skills/agent_audit.rs
src/modules/tools/skill_discovery.rs
```

Có thể cập nhật:

```text
src/modules/skills/agent.rs
src/modules/skills/load.rs
src/modules/tools/skill_search.rs
```

Tests:

```text
tests/skills_agent_runtime.rs
tests/skills_agent_policy.rs
tests/skills_agent_audit.rs
```

Tên file có thể thay đổi theo runtime convention, nhưng không được tạo adapter thứ hai ngoài shared search/load domain.

## 10. Tests bắt buộc

### Context/authorization

```text
server binds project A;
agent cannot override to project B;
None is global-only;
Admin policy preserved;
non-member rejection nếu membership được mở;
```

### Discover/load workflow

```text
discover -> select -> load success;
selected skill must belong to result set;
checksum mismatch rejected;
revision mismatch rejected;
stale/deleted/invalid rejected;
project/global precedence preserved;
reference limits enforced;
```

### Runtime/error

```text
runtime timeout bounded;
tool error typed and redacted;
agent retry không bypass scope;
partial tool result không được coi là verified skill;
content budget enforced;
```

### Audit/security

```text
skill use evidence contains checksum/revision;
no credential/token/private key in audit;
no raw skill secret leakage;
no arbitrary filesystem/network fetch;
```

### Parity

```text
runtime tool semantics == shared domain semantics;
CLI/HTTP/domain results remain compatible;
R10 Phase 2 regression không fail;
```

## 11. Validation

Sau implementation:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent_runtime --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_policy --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_audit --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
runtime integration
context/authorization
search/load consistency
content budget
security/audit
Phase 2 regression
passed
failed
ignored
blocked
local validation
remote exact-SHA validation
```

## 12. Acceptance criteria

Phase 3 chỉ PASS khi:

```text
runtime framework/adapter contract được xác định;
server-bound project context không bị override;
discover -> select -> load production workflow pass;
checksum/revision/scope guards pass;
content/reference limits pass;
authorization policy pass;
audit evidence secret-free pass;
error/retry/timeout behavior bounded;
Phase 2 regression pass;
local và remote evidence được report đúng.
```

Trạng thái hợp lệ:

```text
PASS
PARTIAL
DEFERRED
BLOCKED
NOT IMPLEMENTED
```

Nếu chưa có runtime framework:

```text
Phase 3 runtime integration: DEFERRED
Phase 2 skill discovery/load domain: vẫn PASS theo R10
```

Không hạ thấp kết quả Phase 2 chỉ vì Phase 3 runtime chưa mở.

## 13. Không triển khai trong Phase 3 R1

```text
embedding
LLM query expansion
cross-language semantic search
MCP nếu chưa có product/runtime contract
per-project membership nếu chưa có authorization requirement
automatic skill watcher/incremental cache
credential or secret persistence
```

## 14. Deliverables

```text
docs/skills/phase-3/revision-1.md
```

Sau implementation tạo:

```text
docs/skills/phase-3/revision-1-rp.md
```

Nếu runtime chưa có framework, report phải ghi rõ plan-only/deferred thay vì tạo implementation giả.
