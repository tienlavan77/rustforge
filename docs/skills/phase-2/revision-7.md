# ForgeRust Skills cho Agent — Phase 2 / Revision 7
## Hướng dẫn tiếp theo sau `revision-6-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: xác nhận local skill search/load đã ổn định và chuẩn bị agent-facing integration mà không giả lập runtime agent.
>
> Nguồn: `docs/skills/phase-2/revision-6-rp.md`, `docs/skills/phase-2/revision-6.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PASS local domain/loader / DEFERRED runtime agent / READY FOR NEXT IMPLEMENTATION

## 1. Kết luận R6

R6 đã đạt local domain và loader contract:

```text
Skill Phase 2 / Revision 6: PASS local domain and loader contract
Agent contract: PASS local
Agent runtime integration: DEFERRED — no runtime agent framework exists
Per-project membership authorization: DEFERRED — Admin-only policy remains current
Remote CI: NOT RUN
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_load: 1 passed
skills_agent: 3 passed
skill_search: 2 passed
skills_api: 5 passed
skills_cli: 3 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
```

Đã có:

```text
SkillLoadRequest bounded
load bằng skill_id + project scope
checksum/revision verification
active-status guard
global/project visibility
bounded reference loading
skills::agent::load_selected
project isolation
```

Không mở rộng thành runtime agent PASS, per-project membership PASS hoặc remote CI PASS.

## 2. Mục tiêu R7

R7 tập trung vào **integration contract cho agent-facing workflow**:

```text
agent/server context
-> skill_search
-> selected skill_id + checksum
-> load_selected
-> bounded SkillDocument
-> agent consumer contract
```

Nếu repository chưa có runtime agent framework, R7 chỉ cần:

```text
production domain adapter
stable request/response contract
end-to-end domain integration tests
explicit runtime status = DEFERRED
```

Không tạo fake runtime hoặc thêm MCP/LLM dependency.

## 3. Audit trước khi code

Đọc:

```text
src/modules/skills/agent.rs
src/modules/tools/skill_search.rs
src/modules/skills/model.rs
src/modules/skills/repository.rs
src/modules/skills/ingest.rs
src/modules/projects/mod.rs
src/modules/projects/search_handler.rs
src/app_state.rs
tests/skills_agent.rs
tests/skill_load.rs
tests/skill_search.rs
tests/skills_api.rs
```

Xác định:

```text
search result chứa đủ skill_id/scope/checksum/revision chưa;
load_selected nhận expected checksum/revision chưa;
server-bound project context có bị caller override không;
reference bounds có được giữ xuyên suốt không;
search và load cùng catalog revision semantics chưa.
```

Tuân thủ ForgeRust coder skill:

```text
không SQL trong agent adapter;
project scope bind ở domain/repository;
content/reference bounded;
checksum evidence giữ nguyên;
function/file mới có bilingual documentation.
```

## 4. Agent discovery workflow contract

Tạo hoặc hoàn thiện contract tương đương:

```rust
pub struct AgentSkillDiscoveryRequest {
    pub project_id: Option<u64>,
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: u16,
    pub include_references: bool,
    pub reference_limit: u16,
}
```

Flow:

```text
server/runtime binds project_id
-> skill_search::search
-> select result by skill_id + scope + checksum
-> skills::agent::load_selected
-> return bounded skill document
```

Không cho agent request tự nâng scope:

```text
project A không dùng project_id B;
project_id None chỉ global;
không có unrestricted all-project mode;
```

Nếu search trả nhiều result, selected skill phải được kiểm tra thuộc tập result hoặc được load bằng identity/scope/checksum hợp lệ; không load tùy ý chỉ bằng slug.

## 5. Result/load consistency

Bổ sung guard:

```text
search result checksum == load request expected_checksum;
search result revision == load request expected_revision;
search result scope == load scope;
search result status active == load status active;
```

Nếu catalog thay đổi giữa search và load:

```text
checksum mismatch/revision mismatch -> typed stale/conflict error;
không trả nội dung mới dưới evidence cũ;
agent phải search lại hoặc xử lý remediation rõ ràng.
```

Không cache content chưa có revision-safe contract.

## 6. Reference loading contract

`include_references` phải bounded:

```text
reference_limit bounded;
content bytes bounded;
parent skill identity verified;
reference checksum/revision nếu model có;
```

Mặc định có thể trả metadata/excerpt thay vì toàn bộ reference. Không fetch external URL, không đọc path ngoài catalog/approved boundary.

Nếu reference bị deleted/stale giữa search và load:

```text
trả trạng thái/error rõ;
không silently trả reference khác cùng tên;
parent skill vẫn phải giữ scope guard.
```

## 7. Adapter options

Không bắt buộc thêm CLI/HTTP endpoint nếu agent runtime chưa có consumer. Nếu cần expose contract:

```text
CLI: forgerust skills discover --project-id ...
HTTP: GET /api/projects/{id}/skills/discover
```

Các endpoint này phải là adapter mỏng và dùng:

```text
AgentSkillDiscoveryRequest
-> search
-> load_selected
```

Không trả full catalog/content không giới hạn.

## 8. Tests bắt buộc

Tạo hoặc mở rộng:

```text
tests/skills_agent.rs
tests/skill_load.rs
tests/skill_search.rs
```

### End-to-end domain workflow

```text
search project A -> selected skill A -> load A thành công;
search project A không trả B;
None context -> global result -> global load;
selected skill checksum đúng -> load pass;
checksum mismatch -> typed stale/conflict;
revision mismatch -> typed stale/conflict;
selected skill scope mismatch -> reject;
stale/deleted/invalid -> không load như active;
```

### Reference

```text
include_references false -> không trả full references;
include_references true -> bounded;
reference_limit/bytes enforce;
reference parent mismatch -> reject;
```

### Security/parity

```text
agent context server-bound;
caller không override project scope;
search/load fields nhất quán;
không SQL/raw repository từ adapter;
no secret/raw environment/full unbounded content.
```

Nếu runtime framework chưa có:

```text
contract/domain integration: PASS local;
runtime integration: DEFERRED.
```

## 9. Validation

```bash
cargo fmt --check
cargo check --all-targets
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

Report tách:

```text
agent discovery contract
search/load consistency
reference bounds
scope/security
Phase 1/2 regression
passed
failed
ignored
blocked
full local validation
remote CI exact SHA hoặc NOT RUN
runtime integration = DEFERRED nếu chưa có framework
```

## 10. Acceptance R7

R7 chỉ PASS local khi:

```text
search -> select -> load workflow production domain chạy được;
checksum/revision/scope consistency pass;
active/stale/deleted/invalid guard pass;
reference bounds pass;
server-bound project context pass;
project isolation pass;
Phase 1/2 regression pass;
full local validation report trung thực.
```

Status riêng:

```text
Agent runtime integration: DEFERRED — no runtime framework
Per-project membership authorization: DEFERRED — Admin-only policy
```

Nếu thiếu consistency/fault-path evidence:

```text
Skill Phase 2 / Revision 7: PARTIAL
```

Nếu chỉ có design:

```text
Skill Phase 2 / Revision 7: NOT IMPLEMENTED
```

## 11. Handoff

Sau implementation tạo:

```text
docs/skills/phase-2/revision-7-rp.md
```

Chỉ mở runtime agent integration khi repository có runtime framework hoặc product cung cấp contract rõ. Embedding, LLM expansion, MCP và cross-language semantic search vẫn deferred.
