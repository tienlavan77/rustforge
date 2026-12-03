# ForgeRust Skills cho Agent — Phase 1 / Revision 3
## Shared ingest service sau `revision-2-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: nối parser/scanner R2 với database catalog bằng shared ingest service cho folder scan, CLI input và API input.
>
> Nguồn: `revision-2-rp.md`, `revision-2.md`, `docs/skills/plan.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Nghiệm thu R2

R2 đã đạt local scope:

```text
bounded SKILL.md parser: PASS
frontmatter hiện tại + optional metadata: PASS
heading capture: PASS
server-side SHA-256 checksum: PASS
relative reference validation: PASS
FileService-only scanner: PASS
invalid skill không làm mất valid result: PASS
deterministic ordering/limits: PASS
R1 metadata regression: PASS local
```

Validation R2:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
all-targets: PASS với một pre-existing ignored test
remote CI: NOT RUN
```

Có thể nghiệm thu:

```text
Skill catalog Phase 1 / Revision 2: PASS local parser and scanner
```

Không mở rộng claim sang database ingest, CLI/API, search hoặc watcher.

## 2. Mục tiêu R3

R3 phải tạo một service dùng chung để đưa `ParsedSkill` và references vào database:

```text
Folder scanner
CLI input
HTTP/API input
        -> SkillIngestRequest
        -> validate + normalize + checksum
        -> transactional upsert skills/references
        -> SkillIngestResult
```

Không copy logic persistence vào scanner, CLI hoặc HTTP handler.

## 3. Files cần tạo/cập nhật

Tạo:

```text
src/modules/skills/ingest.rs
tests/skill_ingest.rs
```

Có thể cập nhật:

```text
src/modules/skills/mod.rs
src/modules/skills/model.rs
src/modules/skills/error.rs
src/modules/skills/repository.rs
```

Không tạo CLI/API endpoint trong R3. Các adapter sẽ dùng service này ở phase sau.

## 4. Ingest request contract

Tạo model domain tương đương:

```rust
pub enum SkillIngestSource {
    Folder,
    Cli,
    Api,
}

pub struct SkillIngestRequest {
    pub scope: SkillScope,
    pub source: SkillIngestSource,
    pub metadata: SkillMetadata,
    pub content: String,
    pub references: Vec<SkillReferenceInput>,
}
```

Yêu cầu:

```text
scope bắt buộc và rõ ràng;
Global -> project_id NULL;
Project(N) -> project_id = N;
source chỉ là evidence/audit context, không phải authorization;
checksum server-side;
request/content/references bounded;
không tin checksum do caller gửi;
```

Nếu request đến từ folder scanner, tận dụng `ParsedSkill`/`SkillReferenceInput` đã được R2 validate. Nếu đến từ CLI/API, vẫn phải đi qua cùng validator/normalizer; không bỏ qua parser hoặc path policy.

## 5. Ingest workflow

Thứ tự bắt buộc:

```text
validate scope/project
-> validate metadata/content/references
-> normalize slug/metadata theo contract
-> compute skill checksum
-> compute reference checksums
-> resolve existing row theo scope + slug + version
-> classify added/updated/unchanged/conflict
-> begin DB transaction
-> upsert skill
-> replace references atomically
-> commit
-> return result
```

### 5.1 Added/updated/unchanged

```text
không có row cùng scope/slug/version -> added
row có cùng checksum + equivalent metadata -> unchanged
row có khác checksum/metadata -> updated
```

Không tạo duplicate row. Không dùng URL/path làm identity thay cho scope + slug + version.

### 5.2 Conflict

Reject rõ ràng nếu:

```text
scope không hợp lệ;
project không tồn tại;
project skill ghi vào project khác;
metadata identity conflict;
reference duplicate relative_path;
reference path escape;
content vượt limit;
checksum/invariant mismatch;
```

Global và project cùng slug/version là hai scope khác nhau, không conflict. Project N và project M cùng slug/version cũng không conflict.

### 5.3 Transaction

Một skill và references phải được persist atomic:

```text
BEGIN
-> upsert skill
-> replace/delete old references trong đúng skill_id
-> insert new references
-> COMMIT
```

Nếu bất kỳ bước nào lỗi:

```text
ROLLBACK
không có skill success mới
không có reference mồ côi
active row cũ vẫn còn nguyên nếu đang update
không báo success
```

Không dùng transaction database để giả rollback filesystem. R3 chỉ persist dữ liệu đã được scanner/parser đọc thành công.

## 6. Repository requirements

Bổ sung method nếu thiếu:

```text
find_by_scope_slug_version
upsert_skill_by_scope
replace_references_for_skill
find_references_by_skill_id
mark_previous_references_deleted hoặc delete trong transaction
```

Scope SQL phải đúng:

```sql
global: project_id IS NULL
project: project_id = ?
```

Không dùng `project_id = NULL`.

Mọi mutation phải bind scope/project identity. Không có repository method update chỉ nhận slug/path mà thiếu scope.

Khi cập nhật row:

```text
giữ id ổn định nếu contract chọn update;
updated_at/source_revision cập nhật deterministic;
content_checksum mới phải khớp bytes đã ingest;
status = active sau commit thành công;
```

## 7. Scope and authorization boundary

R3 service phải validate project existence cho `SkillScope::Project(id)`. Authorization caller sẽ được adapter enforce ở phase CLI/API, nhưng service không được nhận scope mơ hồ.

Bắt buộc:

```text
Global không cần project row;
Project(N) phải có project N;
Project(N) không được persist vào project M;
project_id NULL không bị biến thành current project ngầm định;
global ingest không overwrite project row;
project ingest không overwrite global row.
```

Nếu service hiện chưa có caller authorization context, ghi rõ service chỉ enforce data scope; adapter sau này phải enforce user authorization trước khi gọi service.

## 8. Lifecycle và result

R3 cần trả result typed, không chỉ boolean:

```text
SkillIngestResult {
    outcome: Added | Updated | Unchanged,
    skill_id,
    scope,
    slug,
    version,
    content_checksum,
    reference_count,
}
```

Lifecycle:

```text
active
```

R3 chỉ xử lý ingest active data. `stale/deleted/invalid` lifecycle scan-wide sẽ hoàn thiện khi có scan orchestration/CLI ở phase sau.

Parse/validation failure:

```text
invalid input
không mutate database
```

## 9. Tests bắt buộc

Tạo `tests/skill_ingest.rs` với production ingest service/repository path:

```text
Folder ParsedSkill global -> added, project_id NULL;
Folder ParsedSkill project N -> added, project_id N;
CLI-style request dùng cùng service;
API-style request dùng cùng service;
global và project cùng slug/version tồn tại độc lập;
project N và M cùng slug/version tồn tại độc lập;
same checksum -> unchanged, không duplicate;
changed checksum -> updated;
references replace atomic;
reference cũ bị thay đúng scope;
DB failure rollback skill + references;
parse/validation failure không mutate;
project không tồn tại bị reject;
project A không ảnh hưởng project B;
global không bị project ingest overwrite;
content/reference bounds hoạt động;
checksum do server tính;
```

Không cần giả lập scanner bằng direct SQL. Có thể tạo `ParsedSkill` fixture, nhưng phải gọi production ingest service và repository.

Nếu fault injection database chưa có seam, thêm test seam nhỏ ở metadata repository boundary; không dùng global flag hoặc env switch.

## 10. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu database environment unavailable:

```text
ghi BLOCKED/IGNORED chính xác;
không claim ingest PASS;
parser/scanner regression vẫn phải chạy độc lập.
```

Report tách:

```text
ingest tests
parser/scanner regression
metadata regression
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
```

## 11. Security gates

Must fix:

```text
ingest global/project sai scope;
project N ghi project M;
project ingest overwrite global;
reference cũ còn mồ côi sau replace;
transaction failure trả success;
checksum lấy từ caller;
content/reference unbounded;
secret trong DB/error/output;
repository mutation thiếu scope;
```

## 12. Acceptance R3

R3 chỉ PASS khi:

```text
Folder/CLI/API-style inputs dùng chung ingest service;
global/project scope persistence đúng;
added/updated/unchanged deterministic;
references atomic và không mồ côi;
DB failure rollback đúng;
validation failure không mutate;
project isolation pass;
checksum server-side pass;
R1 metadata + R2 parser/scanner regression pass;
validation report trung thực.
```

Nếu ingest code đã có nhưng thiếu DB failure/atomicity evidence:

```text
Skill catalog R3: PARTIAL
```

Nếu chỉ có design:

```text
Skill catalog R3: NOT IMPLEMENTED
```

Không claim CLI/API production hoặc skill search ở R3.

## 13. Handoff tiếp theo

Sau R3 tạo:

```text
docs/skills/phase-1/revision-3-rp.md
```

Nếu R3 PASS, phase tiếp theo là CLI/API adapters:

```text
forgerust skills scan
forgerust skills add
POST /api/skills
PUT /api/skills/{scope}/{slug}
```

Các adapter phải gọi shared `SkillIngestService`, không viết persistence riêng.
