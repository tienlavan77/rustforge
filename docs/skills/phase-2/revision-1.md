# ForgeRust Skills cho Agent — Phase 2 / Revision 1
## Shared skill search domain

> Ngày: 2026-12-03
>
> Phạm vi: tìm skill liên quan từ catalog đã ingest để agent áp dụng đúng tiêu chí ForgeRust khi code hoặc review.
>
> Nguồn: `docs/skills/skills-agents.md`, `docs/skills/plan.md`, `docs/skills/phase-1/revision-5-rp.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Tiền đề nghiệm thu Phase 1

Phase 1 đã đạt local adapter/regression scope:

```text
migration/model/repository: PASS local
parser/scanner: PASS local
ingest service: PASS local
CLI/API adapters: PASS local adapter and regression validation
full local all-target validation: PASS
remote CI: NOT RUN
```

Global folder hiện vẫn project-backed do `FileService` yêu cầu project root đăng ký. Phase 2 không tự mở host-level global root; capability đó cần configured root và authorization policy riêng.

## 2. Mục tiêu Phase 2

Tạo shared domain search:

```text
catalog active rows
-> SkillSearchRequest
-> deterministic filtering/ranking
-> SkillSearchResponse
```

Domain này là nguồn dùng chung cho:

```text
CLI search
HTTP search
agent-facing adapter
```

Không đặt SQL/ranking riêng trong adapter.

## 3. Scope semantics

Request:

```rust
pub struct SkillSearchRequest {
    pub project_id: Option<u64>,
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: u16,
}
```

Semantics:

```text
project_id = None
    -> chỉ tìm global skills, project_id IS NULL

project_id = Some(N)
    -> tìm global skills + skills project N
    -> không tìm project khác
```

Nếu cùng `slug`/effective identity xuất hiện ở global và project N:

```text
project N skill > global skill
```

Khuyến nghị trả effective project skill và loại global duplicate cùng slug khỏi kết quả visible search. Nếu chọn trả cả hai, phải có field override/status rõ ràng và test contract.

Không merge content hai scope thành một skill không xác định.

## 4. Files cần tạo/cập nhật

Tạo:

```text
src/modules/tools/skill_search.rs
tests/skill_search.rs
```

Cập nhật nếu cần:

```text
src/modules/tools/mod.rs
src/modules/skills/repository.rs
src/modules/skills/model.rs
```

Chưa thêm CLI/HTTP adapter trong revision này. Chỉ sau khi domain search ổn định mới thêm adapter parity.

## 5. Repository read contract

Bổ sung read methods nếu chưa có:

```text
search_global_skills
search_visible_skills_for_project
find_active_skill_content_by_id_and_scope
find_active_references_by_skill_id
```

SQL scope:

```sql
global:
WHERE project_id IS NULL

project-visible:
WHERE project_id IS NULL OR project_id = ?
```

Luôn bind project ID bằng parameter. Không dùng:

```sql
project_id = NULL
```

Search mặc định chỉ lấy:

```text
status = active
checksum/revision hợp lệ
```

Không trả `stale`, `deleted` hoặc `invalid` như current.

Nếu repository trả cả global/project duplicate, domain layer xử lý precedence; repository không được loại bỏ row một cách ngầm định nếu chưa có contract.

## 6. Search response

Response cần có:

```text
skill_id
project_id/scope
slug
name
description
source_path
version
content_checksum
source_revision
status
score
matched_fields
references
```

Không trả toàn bộ content mặc định. Nội dung skill/reference sẽ được load ở operation riêng với scope và checksum guard.

Mọi output phải bounded và không chứa secret/raw database error.

## 7. Normalize và validation

Normalize deterministic:

```text
trim
bounded length
case folding theo policy
tokenize ổn định
```

Reject:

```text
query vượt MAX_QUERY_CHARS
language/task vượt giới hạn
limit = 0 nếu contract không cho phép
limit vượt MAX_SEARCH_LIMIT
project_id = 0
```

Không suy luận semantic bằng embedding/LLM. Không suy ra language/task từ tên file hoặc tên skill nếu metadata không khai báo.

Có thể tái sử dụng helper normalize của code search nếu không làm thay đổi semantics code search hiện tại.

## 8. Deterministic ranking

Trọng số đề xuất:

```text
name/slug: cao nhất
triggers/tasks/languages
description
heading/reference title
body/reference content: thấp hơn
```

`matched_fields` chỉ chứa field thực sự match. Không ghi field theo giả định từ tên hoặc path.

Sort phải là total ordering:

```text
score DESC
project-specific precedence DESC
priority DESC
slug ASC
version ASC
id ASC
```

Same fixture + same request + same catalog revision phải cho cùng thứ tự.

Không dùng database row order làm tie-breaker.

## 9. Lifecycle và checksum

Search chỉ trả skill khi:

```text
status = active
content_checksum hợp lệ
source_revision hợp lệ theo repository contract
```

Kết quả phải trả evidence:

```text
checksum
source_revision
scope
source_path
```

Nếu skill/reference stale, deleted, invalid hoặc checksum mismatch:

```text
không trả như current;
trả error/skip theo contract rõ ràng;
không silently biến thành active.
```

Project delete phải không để skill project đó xuất hiện trong search. Global skill vẫn phải visible cho project khác.

## 10. Project precedence

Khi tìm trong project N:

```text
lấy global + project N
group theo effective slug/identity
project row thắng global row khi trùng
giữ metadata project scope trong response
```

Project M không được tham gia group hoặc ranking.

Test phải chứng minh:

```text
project N override global;
project M không làm thay đổi kết quả N;
global-only request không trả project row;
```

## 11. Tests bắt buộc

Tạo `tests/skill_search.rs` với production search domain/repository path:

### Scope

```text
global-only chỉ trả project_id NULL;
project N trả global + project N;
project N không trả project M;
project override thắng global;
project delete không còn stale result;
global vẫn tồn tại sau project delete.
```

### Filters

```text
query match name/slug;
query match triggers;
query match task/language;
query match description;
query match reference title/body nếu contract hỗ trợ;
empty result;
invalid/oversized query;
limit bounds.
```

### Ranking

```text
exact name trước description-only match;
trigger/task/language score deterministic;
tie-breaker ổn định;
matched_fields evidence-backed;
same request + same catalog revision -> same order.
```

### Lifecycle/security

```text
stale không trả như active;
deleted không trả;
invalid không trả;
checksum/revision đúng;
reference thuộc đúng skill;
cross-project read không xảy ra;
response bounded và secret-free.
```

Không dùng direct SQL để giả lập search acceptance. Có thể seed qua ingest/repository convention, nhưng phải gọi production search path.

## 12. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
search tests
Phase 1 regression
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
```

Không claim search PASS chỉ vì compile hoặc repository query pass.

## 13. Security gates

Must fix:

```text
project N đọc project M;
project_id NULL query sai thành tất cả projects;
stale/deleted/invalid trả như active;
project override không deterministic;
ranking dựa database row order;
matched_fields không có evidence;
unbounded query/limit/content;
secret/raw DB error trong response;
SQL/ranking riêng trong CLI/HTTP adapter.
```

## 14. Acceptance Phase 2 / Revision 1

Chỉ báo PASS khi:

```text
shared production skill search tồn tại;
global/project visibility đúng;
project precedence đúng;
active/stale/deleted/invalid guard đúng;
deterministic ranking/order;
filters và limits bounded;
matched_fields evidence-backed;
checksum/revision/reference evidence trả đúng;
project isolation pass;
Phase 1 regression pass;
full local validation được report trung thực.
```

Nếu search code đã có nhưng thiếu scope/precedence/lifecycle tests:

```text
Skill search Phase 2: PARTIAL
```

Nếu chỉ có design:

```text
Skill search Phase 2: NOT IMPLEMENTED
```

Remote CI chỉ claim khi chạy đúng exact commit SHA.

## 15. Handoff tiếp theo

Sau implementation tạo:

```text
docs/skills/phase-2/revision-1-rp.md
```

Nếu Phase 2 / R1 PASS, revision tiếp theo mới thêm:

```text
CLI project skills search
GET /api/projects/{id}/skills/search
agent-facing skill discovery adapter
```

Tất cả adapter phải dùng:

```text
SkillSearchRequest -> skill_search::search -> SkillSearchResponse
```
