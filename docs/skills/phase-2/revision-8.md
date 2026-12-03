# ForgeRust Skills cho Agent — Phase 2 / Revision 8
## Hướng dẫn tiếp theo sau `revision-7-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: chốt agent discovery domain contract và chuẩn bị nghiệm thu remote; không giả lập runtime agent.
>
> Nguồn: `docs/skills/phase-2/revision-7-rp.md`, `docs/skills/phase-2/revision-7.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PASS local domain contract / DEFERRED runtime agent / READY FOR RELEASE VERIFICATION

## 1. Kết luận R7

R7 đã hoàn thiện workflow production domain:

```text
AgentSkillDiscoveryRequest
search -> select -> load
selected skill_id thuộc result set
load dùng checksum/revision/scope evidence
global-only semantics cho None context
project isolation cho bound context
content/reference bounds
checksum/revision guards
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_agent: 4 passed
skill_load: 1 passed
skill_search: 2 passed
skills_api: 5 passed
skills_cli: 3 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
remote CI: NOT RUN
```

Có thể nghiệm thu local:

```text
Skill Phase 2 / Revision 7: PASS local agent discovery contract
Search -> select -> load consistency: PASS local
Project/global scope isolation: PASS local
```

Giữ rõ:

```text
Agent runtime integration: DEFERRED — no runtime agent framework
Per-project membership authorization: DEFERRED — Admin-only policy
Remote CI: NOT RUN
```

## 2. Mục tiêu R8

R8 không cần code production mới nếu audit không phát hiện lỗi. Mục tiêu chính:

```text
1. audit final domain behavior và documentation;
2. chạy remote CI trên exact commit SHA nếu release evidence yêu cầu;
3. xác nhận runtime agent vẫn DEFERRED đúng lý do;
4. xác nhận không có semantic extension ngoài scope;
5. ghi report release status trung thực.
```

Không mở thêm:

```text
runtime agent framework
MCP
LLM/embedding
cross-language semantic search
per-project membership authorization
FULLTEXT
watcher/incremental cache
```

## 3. Audit final domain

Đọc:

```text
src/modules/skills/agent.rs
src/modules/tools/skill_search.rs
src/modules/skills/repository.rs
src/modules/skills/model.rs
tests/skills_agent.rs
tests/skill_load.rs
tests/skill_search.rs
docs/skills/phase-2/revision-7-rp.md
```

Kiểm tra không regression:

```text
None context chỉ global;
project context chỉ global + project đó;
selected skill thuộc search result;
checksum/revision/scope được dùng khi load;
stale/deleted/invalid không load như active;
reference bounds giữ nguyên;
không SQL/raw repository từ agent adapter;
không external content fetch;
```

Nếu audit phát hiện bug, chỉ sửa bug có evidence; không thêm capability speculative.

## 4. Remote CI exact SHA

Nếu cần release/remote evidence:

```text
xác định commit SHA chứa R7;
workflow checkout đúng exact SHA;
chạy full skill/domain suites;
ghi workflow/run ID và runner;
ghi ignored/blocked tests;
không dùng branch tip hoặc SHA khác để claim.
```

Lệnh tối thiểu trên CI:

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

Không log credential, raw environment hoặc full skill content.

## 5. Runtime agent status

Repository chưa có runtime agent framework. R8 phải ghi rõ:

```text
agent discovery domain contract: PASS local
runtime agent integration: DEFERRED
```

Không gọi `skills::agent::discover_and_load` là runtime agent execution. Đây là domain adapter có thể được runtime tương lai sử dụng.

Nếu product muốn mở runtime sau này, tạo revision/plan riêng với:

```text
runtime lifecycle
context binding
tool authorization
approval policy
content limits
error/retry semantics
```

## 6. Acceptance matrix

### Local

```text
Skill Phase 2 / Revision 7: PASS local agent discovery contract
Search -> select -> load: PASS local
Scope isolation: PASS local
```

### Remote

```text
remote exact-SHA validation: PASS
```

chỉ được ghi khi CI đúng SHA pass. Nếu chưa chạy:

```text
remote CI: NOT RUN
release verification: PARTIAL
```

### Deferred

```text
runtime agent integration: DEFERRED
per-project membership authorization: DEFERRED
semantic extensions: DEFERRED
```

Deferred không phải test failure và không được đổi thành PASS giả.

## 7. Validation nếu có code sửa

Nếu audit không sửa code, chỉ cần ghi rõ R7 local evidence và remote status. Nếu có sửa code, chạy lại đầy đủ:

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

## 8. Deliverable

Sau khi audit/remote validation tạo:

```text
docs/skills/phase-2/revision-8-rp.md
```

Report cần ghi:

```text
exact commit SHA
local domain evidence
remote workflow/run ID hoặc NOT RUN
runtime agent status
membership policy status
ignored/blocked tests
semantic scope exclusions
final PASS/PARTIAL/BLOCKED
```

Không sửa report R7; R7 giữ historical local evidence.
