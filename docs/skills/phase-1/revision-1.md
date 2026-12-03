# ForgeRust Skills cho Agent — Phase 1 / Revision 1
## Migration, model và repository

> Ngày: 2026-12-03
>
> Parent specification: `docs/skills/skills-agents.md`
>
> Implementation plan: `docs/skills/plan.md`
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Mục tiêu

Phase 1 tạo persistent catalog cho skill global và project-specific.

Semantics bắt buộc:

```text
project_id IS NULL
    -> global skill dùng chung toàn ForgeRust

project_id = N
    -> skill riêng hoặc override của project N
```

Khi agent làm việc trong project N, các phase sau sẽ tìm:

```text
global skills
+ skills của project N
- skills của project khác
```

Phase 1 chỉ triển khai:

```text
migration
model
repository
metadata tests
```

Chưa triển khai:

```text
frontmatter parser
folder scan
CLI/API ingest
skill search
agent adapter
watcher/incremental ingest
embedding/LLM/MCP
```

## 2. Files cần tạo

Migration mới, không sửa migration cũ:

```text
migrations/<timestamp>_create_skills.up.sql
migrations/<timestamp>_create_skills.down.sql
```

Module:

```text
src/modules/skills/mod.rs
src/modules/skills/model.rs
src/modules/skills/error.rs
src/modules/skills/repository.rs
```

Tests:

```text
tests/skills_metadata.rs
```

Timestamp migration phải kiểm tra không trùng với migration hiện có.

## 3. Schema đề xuất

### 3.1 Bảng `skills`

Các trường tối thiểu:

```text
id BIGINT UNSIGNED
project_id BIGINT UNSIGNED NULL
slug VARCHAR bounded
name VARCHAR bounded
description TEXT/VARCHAR bounded
source_path VARCHAR bounded
source_scope VARCHAR bounded
version VARCHAR bounded
languages JSON hoặc representation theo DB convention
tasks JSON hoặc representation theo DB convention
triggers JSON hoặc representation theo DB convention
priority bounded integer
precedence VARCHAR bounded
content MEDIUMTEXT/TEXT bounded bởi application policy
content_checksum VARCHAR bounded
status VARCHAR bounded
source_revision VARCHAR bounded
created_at TIMESTAMP(6)
updated_at TIMESTAMP(6)
```

Không lưu:

```text
password
token/PAT/OAuth/refresh token
private key
credential helper secret
```

### 3.2 Bảng `skill_references`

```text
id BIGINT UNSIGNED
skill_id BIGINT UNSIGNED
relative_path VARCHAR bounded
title VARCHAR bounded
content MEDIUMTEXT/TEXT bounded bởi application policy
content_checksum VARCHAR bounded
status VARCHAR bounded
created_at TIMESTAMP(6)
updated_at TIMESTAMP(6)
```

Foreign key:

```text
skill_id REFERENCES skills(id) ON DELETE CASCADE
```

### 3.3 Project foreign key

```text
skills.project_id REFERENCES projects(id) ON DELETE CASCADE
```

Khi project bị xóa:

```text
project-scoped skills bị xóa theo cascade
global skills có project_id NULL và vẫn tồn tại
```

## 4. Scope và uniqueness

Không dùng unique trực tiếp chỉ trên:

```sql
(project_id, slug, version)
```

vì MariaDB cho phép nhiều row `NULL` trong unique index.

Phải chọn một strategy tương thích MariaDB/CI, ví dụ generated scope key:

```text
scope_key = COALESCE(project_id, 0)
```

Unique:

```text
(scope_key, slug, version)
```

Yêu cầu:

```text
một global slug/version không duplicate;
một project không duplicate cùng slug/version;
project khác có thể có cùng slug/version;
project_id > 0 khi khác NULL;
```

Nếu dùng strategy khác, phải ghi rõ và test trên MariaDB version thực tế.

## 5. Model contract

`model.rs` cần biểu diễn rõ scope, không dùng string mơ hồ:

```rust
pub enum SkillScope {
    Global,
    Project(u64),
}
```

Model cần tương ứng:

```text
Skill
SkillReference
SkillMetadata
SkillStatus
```

Yêu cầu model:

```text
nullable project_id map đúng;
status không gộp active/stale/deleted/invalid;
checksum không bị coi là user-provided truth;
content và metadata bounded theo policy;
```

`project_id = NULL` phải được biểu diễn khác với `project_id = Some(id)` trong Rust.

## 6. Repository contract

Repository chỉ xử lý persistence; chưa parse Markdown hoặc ranking.

API tối thiểu nên có:

```text
find_global_by_slug_and_version
find_project_by_slug_and_version
find_visible_for_project
insert_skill
update_skill
upsert_skill_by_scope
replace_references_for_skill
find_references_by_skill_id
mark_skill_status_by_scope
delete_skill_by_scope
```

Mọi query phải xử lý nullable scope đúng SQL:

```sql
project_id IS NULL
```

Không dùng:

```sql
project_id = NULL
```

Visible query cho project N:

```sql
WHERE project_id IS NULL OR project_id = ?
```

Nhưng repository không được tự chọn project override nếu chưa có contract; nếu trả cả hai row, giữ thông tin scope để domain search xử lý precedence ở phase sau.

Mọi mutation phải có scope rõ:

```text
upsert global -> project_id IS NULL / scope key = 0
upsert project -> project_id = N
```

Không dùng path, slug hoặc URL làm authorization scope.

## 7. Transaction và reference handling

Khi phase 1 có thao tác skill + references:

```text
transaction begin
-> upsert skill
-> replace/insert references
-> commit
```

Nếu một bước lỗi:

```text
rollback database transaction
không để reference mồ côi
không báo success
```

Không cần filesystem ingest trong Phase 1. Không dùng transaction database để giả rollback filesystem.

## 8. Typed errors

`error.rs` cần phân biệt tối thiểu:

```text
SkillNotFound
SkillScopeConflict
SkillRepositoryError
SkillReferenceNotFound
InvalidSkillScope
```

Lỗi database phải giữ context operation/scope nhưng không chứa secret hoặc raw connection details.

## 9. Tests bắt buộc

`tests/skills_metadata.rs` phải kiểm tra bằng repository/production DB path phù hợp convention hiện tại:

```text
migration up tạo được skills và skill_references;
migration down xóa đúng bảng mới;
global skill project_id NULL insert/read;
project skill project_id = N insert/read;
project N không đọc skill project M;
global và project cùng slug/version không conflict sai scope;
cùng global slug/version duplicate bị reject/upsert theo contract;
cùng project slug/version duplicate bị reject/upsert theo contract;
project khác nhau được phép cùng slug/version;
project delete cascade xóa project skill;
global skill không bị cascade;
skill delete cascade xóa references;
nullable scope query dùng IS NULL đúng;
secret fields không tồn tại trong schema/model;
```

Không giả lập acceptance bằng direct SQL thay cho repository path nếu test đang kiểm tra repository behavior. Có thể seed project fixture theo test convention hiện tại.

## 10. Validation

Codex cần chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Migration phải được kiểm tra trên MariaDB version dùng trong CI:

```text
up success
down success
foreign key/cascade
unique NULL/global scope semantics
```

Report phải tách:

```text
passed
failed
ignored
blocked
pre-existing warnings
local validation
remote CI exact SHA hoặc NOT RUN
```

Không claim Phase 1 PASS nếu test database bị ignored hoặc chỉ compile thành công.

## 11. Security/invariant gates

Must fix:

```text
project N đọc/sửa skill project M;
global skill bị cascade theo project;
unique index cho phép duplicate global ngoài contract;
query dùng project_id = NULL;
reference mồ côi sau skill failure;
secret column hoặc raw DB credential;
repository nhận scope mơ hồ;
sửa migration cũ thay vì migration mới.
```

## 12. Acceptance Phase 1

Phase 1 chỉ PASS khi có evidence:

```text
migration up/down pass;
model nullable scope đúng;
global/project persistence pass;
project isolation pass;
cascade semantics pass;
unique global/project scope pass;
reference cascade pass;
repository queries xử lý NULL đúng;
no secret fields;
local validation report đầy đủ.
```

Nếu migration/model/repository đã code nhưng thiếu database integration evidence:

```text
Skill catalog Phase 1: PARTIAL
```

Nếu chỉ có tài liệu:

```text
Skill catalog Phase 1: NOT IMPLEMENTED
```

Remote CI chỉ được claim khi chạy đúng exact commit SHA.

## 13. Handoff cho Codex

Codex bắt đầu bằng:

```text
1. kiểm tra migration timestamp không trùng;
2. đọc schema/repository conventions hiện tại;
3. tạo migration up/down;
4. tạo skills module/model/error/repository;
5. đăng ký module trong src/modules/mod.rs nếu cần;
6. tạo database integration tests;
7. chạy validation;
8. tạo report:
   docs/skills/phase-1/revision-1-rp.md
```

Không code parser, scanner, CLI/API hoặc search trong Phase 1.
