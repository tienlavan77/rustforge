# ForgeRust Skills cho Agent — Phase 2 / Revision 6
## Shared skill search sau `revision-5-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: chuyển sang phase kế tiếp — tìm skill liên quan từ catalog đã ingest.
>
> Nguồn: `revision-5-rp.md`, `docs/skills/plan.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Nghiệm thu R5

R5 đã đóng các khoảng trống adapter:

```text
CLI scan dùng project-relative root + FileService confinement
CLI scan ingest qua shared ingest
CLI invalid result và deterministic summary
dry-run không ingest mutation
CLI add giữ global/project scope
HTTP route giữ authentication/Admin RBAC
HTTP URL/body scope và slug conflict validation
full local all-target validation sau final changes
```

Evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_cli: 2 passed
skills_api: 1 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo test --all-targets: PASS
remote CI: NOT RUN
```

Có thể nghiệm thu:

```text
Skill catalog Phase 1 / Revision 5: PASS local adapter and regression validation
```

Hai ignored test pre-existing không được tính vào skill catalog acceptance. R5 cũng ghi rõ global folder hiện vẫn **project-backed** vì `FileService` yêu cầu project root đăng ký. Không được claim host-level global folder ingest đã triển khai.

## 2. Chuyển phase

R5 đã đủ điều kiện chuyển sang shared skill search:

```text
catalog active data
-> SkillSearchRequest
-> deterministic ranking/filter
-> SkillSearchResponse
```

R6 không mở rộng:

```text
host-level global root
embedding/LLM
MCP
watcher/incremental ingest
FULLTEXT speculative
```

Host-level global root sẽ là capability riêng sau khi có configured root và authorization policy.

## 3. Mục tiêu R6

Tạo domain search dùng chung cho agent và các adapter tương lai:

```text
src/modules/tools/skill_search.rs
```

Search chỉ đọc catalog đã ingest, mặc định chỉ trả skill:

```text
status = active
checksum/revision hợp lệ
```

Scope:

```text
project_id = None
    -> chỉ global skills

project_id = Some(N)
    -> global skills + skills project N
    -> không skills project khác
```

Nếu cùng slug:

```text
project N skill > global skill
```

Không merge nội dung global/project thành một bản không xác định. Kết quả phải giữ scope, path, checksum, version và revision.

## 4. Search contract

Model đề xuất:

```rust
pub struct SkillSearchRequest {
    pub project_id: Option<u64>,
    pub query: String,
    pub language: Option<String>,
    pub task: Option<String>,
    pub limit: u16,
}
```

Giới hạn bắt buộc:

```text
query bounded
language/task bounded
limit bounded bằng constant rõ ràng
không query raw SQL từ adapter
```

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

Không trả toàn bộ content mặc định. Agent có thể dùng skill ID/checksum để gọi bước load content được kiểm soát sau đó.

## 5. Repository search methods

Bổ sung repository read path nếu chưa có:

```text
search_global_skills
search_visible_skills_for_project
find_active_skill_content_by_id_and_scope
find_active_references_by_skill_id
```

Query phải:

```text
global: project_id IS NULL
project-visible: project_id IS NULL OR project_id = ?
status = 'active'
project scope bind bằng parameter
limit bounded
```

Không lấy stale/deleted/invalid như current.

Nếu query trả cả global và project duplicate slug, domain service xử lý precedence; repository không silently drop một row nếu contract chưa quy định.

## 6. Deterministic ranking

R6 chỉ dùng matching deterministic, không embedding/LLM.

Trọng số đề xuất theo thứ tự:

```text
name/slug: cao nhất
triggers/tasks/languages
description
heading/reference title
body/reference searchable text: thấp hơn
```

`matched_fields` phải evidence-based, chỉ ghi field thực sự match.

Sort cuối phải total ordering:

```text
score DESC
project-specific precedence DESC
priority DESC
slug ASC
version ASC
id ASC
```

Không dùng database row order làm tie-breaker.

Nếu project skill override global skill cùng slug:

```text
ưu tiên project skill;
không trả global duplicate nếu contract chọn effective result;
hoặc trả cả hai nhưng phải có explicit overridden/status semantics.
```

Chọn một behavior và test rõ ràng. Khuyến nghị: trả effective project skill trước và không trả global duplicate cùng slug trong kết quả visible search.

## 7. Search input normalization

Tái sử dụng helper normalize deterministic hiện có nếu phù hợp, nhưng không làm thay đổi semantics của code search ngoài scope.

Normalize:

```text
trim/bounded
case folding theo policy
tokenize deterministic
không suy luận semantic ngoài metadata/content
```

Không log raw query nếu policy search yêu cầu fingerprint. Error phải bounded.

## 8. Files cần tạo/cập nhật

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

Chưa thêm CLI/HTTP search adapter trong phần đầu R6 nếu domain chưa được test ổn định. Agent-facing adapter dùng domain này ở bước sau.

## 9. Tests bắt buộc

### Scope

```text
global-only request chỉ trả project_id NULL;
project N request trả global + project N;
project N không trả project M;
project skill cùng slug override global theo contract;
project delete không để stale result;
```

### Filters

```text
language match;
task match;
query match name/slug;
query match trigger/description;
query match reference title/body nếu contract hỗ trợ;
empty result;
invalid/oversized query reject;
limit zero/over-limit xử lý đúng;
```

### Ranking

```text
exact name trước weaker description match;
trigger/task/language weighting deterministic;
tie-breaker stable;
same fixture + same request -> same order;
matched_fields chỉ chứa evidence thật;
```

### Lifecycle/checksum

```text
stale không trả như active;
deleted không trả;
invalid không trả;
checksum/revision metadata được trả đúng;
reference chỉ thuộc skill đúng scope;
```

### Security

```text
cross-project read bị reject/không trả row;
content output bounded;
không secret trong response/log/error;
```

Không dùng direct SQL để giả lập search acceptance; seed qua repository/ingest convention rồi gọi production search domain.

## 10. Validation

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
R1–R5 regression
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
```

## 11. Acceptance R6

R6 chỉ PASS khi:

```text
shared skill search domain production path tồn tại;
global/project scope đúng;
project precedence đúng;
active/stale/deleted/invalid guard đúng;
deterministic ranking/order;
filters/limits bounded;
matched_fields evidence-backed;
checksum/revision/reference evidence trả đúng;
project isolation pass;
R1–R5 regression pass;
full local validation report trung thực.
```

Nếu search code đã có nhưng chưa có scope/precedence/lifecycle evidence:

```text
Skill catalog R6: PARTIAL
```

Nếu chỉ có design:

```text
Skill catalog R6: NOT IMPLEMENTED
```

Không claim CLI/API/agent search adapter PASS nếu chưa có parity tests.

## 12. Handoff tiếp theo

Sau khi hoàn tất R6 tạo:

```text
docs/skills/phase-1/revision-6-rp.md
```

Nếu R6 PASS, bước kế tiếp là adapter search:

```text
CLI project skills search
HTTP GET /api/projects/{id}/skills/search
agent-facing tool/adapter
```

Các adapter phải gọi chung:

```text
SkillSearchRequest -> skill_search::search -> SkillSearchResponse
```
