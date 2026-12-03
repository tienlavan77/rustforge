# ForgeRust Skills cho Agent — Phase 1 / Revision 4
## CLI/API adapters sau `revision-3-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: expose shared `SkillIngestService` qua CLI folder scan/user input và HTTP API user input.
>
> Nguồn: `revision-3-rp.md`, `revision-3.md`, `docs/skills/plan.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Nghiệm thu R3

R3 đã triển khai shared ingest production boundary:

```text
Folder/CLI/API-style request dùng chung skills::ingest::ingest
bounded metadata/request
scope validation và project isolation
server-owned skill/reference checksums
transactional skill upsert
atomic reference replacement
stable skill id khi update
Added/Updated/Unchanged outcomes
invalid input reject trước mutation
```

Local evidence:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
MariaDB ingest integration: PASS
full all-target execution sau final ingest edits: chưa lặp lại
remote CI: NOT RUN
```

R3 có thể nghiệm thu ở phạm vi:

```text
Skill catalog Phase 1 / Revision 3: PASS local ingest and scope tests
```

Nhưng không claim full local all-target hoặc remote PASS nếu chưa chạy lại.

## 2. Mục tiêu R4

R4 thêm adapter user-facing, không thêm persistence logic mới:

```text
CLI folder scan
CLI user skill input
HTTP/API user skill input
```

Tất cả phải gọi:

```text
shared SkillIngestService
```

Không copy SQL, parser, checksum hoặc transaction logic vào adapter.

## 3. Scope và commands

Scope phải explicit:

```text
--scope global
    -> project_id = NULL

--project-id <id>
    -> project_id = <id>
```

Không cho truyền cả hai cùng lúc. Không dùng current project ngầm định để biến input thành global hoặc project scope.

### 3.1 CLI scan folder

Contract đề xuất:

```bash
forgerust skills scan \
  --root .agents/skills \
  --scope global \
  --dry-run
```

Và project scope:

```bash
forgerust skills scan \
  --root ./project-skills \
  --project-id 42
```

Scan flow:

```text
parse args
-> resolve/validate scope
-> canonicalize allowed root
-> scanner discover + parse
-> convert ParsedSkill -> SkillIngestRequest(source=Folder)
-> shared ingest
-> render deterministic summary
```

Không cho scan folder tùy ý vượt filesystem boundary. `--dry-run` phải scan/parse/report nhưng không gọi database mutation.

### 3.2 CLI user input

Contract đề xuất:

```bash
forgerust skills add \
  --scope global \
  --name forgerust-coder \
  --description "ForgeRust coding conventions" \
  --content-file ./SKILL.md \
  --dry-run
```

Project scope:

```bash
forgerust skills add \
  --project-id 42 \
  --name project-rust \
  --description "Project-specific Rust rules" \
  --content-file ./SKILL.md
```

Yêu cầu:

```text
ưu tiên --content-file hoặc explicit stdin;
không nhận content dài qua shell argument mặc định;
content-file phải path-safe và bounded;
metadata CLI đi qua cùng validation/normalization;
references nếu hỗ trợ phải cùng SkillIngestRequest;
--dry-run không persist;
--json có schema ổn định;
```

Nếu content-file chứa frontmatter và CLI cũng truyền metadata:

```text
reject conflict;
hoặc chốt một source of truth rõ ràng;
không silently chọn một giá trị.
```

### 3.3 HTTP/API user input

Endpoints đề xuất:

```text
POST /api/skills
PUT /api/skills/{scope}/{slug}
```

Request global:

```json
{
  "scope": "global",
  "name": "forgerust-coder",
  "description": "ForgeRust coding conventions",
  "version": "1",
  "languages": ["rust"],
  "tasks": ["code", "review"],
  "triggers": ["project isolation"],
  "content": "# ForgeRust Coder\n...",
  "references": []
}
```

Request project:

```json
{
  "project_id": 42,
  "name": "project-rust",
  "description": "Project-specific Rust rules",
  "content": "# Project Rust\n..."
}
```

Path/query/body scope conflict phải reject. Với route project-specific, path project ID là authoritative; không cho body override path.

Authorization:

```text
global skill: admin/approved global-skill policy;
project skill: caller có quyền quản lý project đó;
project A không ghi project B;
unauthorized request bị reject trước ingest;
```

Handler chỉ làm:

```text
authenticate/authorize
-> parse request
-> create SkillIngestRequest(source=Api)
-> call shared ingest
-> map typed result/error to response
```

Không thêm SQL hoặc direct filesystem parsing vào handler.

## 4. Dry-run và response contract

CLI/API phải phân biệt:

```text
preflight/dry-run: không mutate database
actual ingest: Added/Updated/Unchanged
invalid: typed validation error
unauthorized: authorization error
```

CLI JSON và API response nên expose:

```text
outcome
skill_id
scope/project_id
slug
version
content_checksum
reference_count
```

Không trả raw database error, connection string, secret hoặc full content mặc định.

## 5. Files cần tạo/cập nhật

CLI:

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/skills.rs
tests/skills_cli.rs
```

Nếu convention cần scan logic riêng:

```text
src/modules/skills/commands.rs hoặc scanner adapter
```

HTTP:

```text
src/modules/skills/handler.rs
src/modules/projects/mod.rs
tests/skills_api.rs
```

Tên file có thể theo convention hiện tại, nhưng boundary phải giữ:

```text
adapter -> shared scanner/ingest service -> repository
```

## 6. Tests bắt buộc

### CLI parser

```text
skills scan parse root/scope/project-id/dry-run/json;
skills add parse metadata/content-file/scope/project-id/dry-run/json;
mutually exclusive scope/project-id reject;
missing content reject;
invalid limit/field length reject;
```

### CLI integration

```text
global scan -> project_id NULL;
project scan -> project_id N;
global add -> shared ingest;
project add -> shared ingest;
dry-run không mutate DB;
added/updated/unchanged output ổn định;
invalid skill không ghi DB;
path escape reject;
project isolation;
secret-free output;
```

### HTTP

```text
POST global skill authorized -> ingest success;
project skill authorized -> ingest success;
unauthorized global -> reject;
unauthorized project -> reject;
path/body project mismatch -> reject;
malformed JSON/oversized content -> reject;
invalid metadata -> typed 4xx;
DB failure -> mapped error, không success giả;
response không lộ secret/raw DB details;
CLI/API cùng outcome/checksum semantics;
```

Không cần test network remote hoặc Git trong R4.

## 7. Security và isolation gates

Must fix:

```text
CLI/API bypass shared ingest;
HTTP body override project path;
project A ghi skill project B;
global skill bị project user sửa trái authorization;
dry-run vẫn ghi DB;
content-file escape root;
unbounded request/body/content;
secret trong output/error;
handler có SQL riêng;
```

## 8. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu database/API environment không chạy được:

```text
ghi BLOCKED/IGNORED chính xác;
không claim adapter PASS từ parser-only tests;
```

Report phải tách:

```text
CLI parser/integration
HTTP auth/scope/integration
R3 ingest regression
R1/R2 regression
passed
failed
ignored
blocked
local full validation
remote CI exact SHA hoặc NOT RUN
```

## 9. Acceptance R4

R4 chỉ PASS khi:

```text
CLI scan dùng scanner + shared ingest;
CLI add dùng shared ingest;
HTTP add/update dùng shared ingest;
global/project scope đúng;
authorization đúng;
dry-run không mutate;
CLI/API result semantics giống nhau;
content/path/request bounded;
secret-free errors/output;
R1/R2/R3 regression pass;
validation report trung thực.
```

Nếu code adapter nhưng thiếu auth/integration evidence:

```text
Skill catalog R4: PARTIAL
```

Nếu chỉ có design:

```text
Skill catalog R4: NOT IMPLEMENTED
```

Không claim skill search hoặc agent adapter ở R4.

## 10. Handoff tiếp theo

Sau implementation tạo:

```text
docs/skills/phase-1/revision-4-rp.md
```

Nếu R4 PASS, phase tiếp theo là shared skill search:

```text
src/modules/tools/skill_search.rs
tests/skill_search.rs
```

Search phải dùng catalog đã ingest và không thêm SQL/ranking riêng trong CLI/API.
