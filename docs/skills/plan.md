# ForgeRust Skills cho Agent — Implementation Plan

> Ngày: 2026-12-03
>
> Source of truth: `docs/skills/skills-agents.md`
>
> Mục tiêu: data hóa skill để agent tìm và áp dụng đúng skill khi code/review trong ForgeRust.

## 1. Quyết định kiến trúc

Skill Markdown là source of truth:

```text
.agents/skills/<skill-slug>/SKILL.md
.agents/skills/<skill-slug>/references/*.md
```

Database là catalog/search projection, không thay thế file gốc.

Scope:

```text
project_id IS NULL -> global skill
project_id = N      -> skill riêng hoặc override project N
```

Khi agent làm việc trong project N:

```text
tìm global skills
+ tìm skills của project N
- không đọc skills của project khác
```

Nếu trùng slug:

```text
project skill > global skill
```

Không đưa skill vào code symbol/import/call/test graph.

## 2. Luồng ingest bắt buộc

Có hai nguồn input, dùng chung một ingest service:

```text
folder scan
CLI/API user input
        -> SkillIngestRequest
        -> validate + normalize
        -> checksum
        -> upsert skill/references
        -> SkillIngestResult
```

### 2.1 Scan folder

Ví dụ:

```bash
forgerust skills scan --root .agents/skills --scope global --dry-run
forgerust skills scan --root ./project-skills --project-id 42
```

Scan cấu trúc:

```text
<root>/<skill-slug>/SKILL.md
<root>/<skill-slug>/references/*.md
```

Bắt buộc:

```text
canonical root
bounded depth/file count/bytes
allowlist SKILL.md và references
no symlink escape
no traversal
scope-local added/updated/unchanged/deleted/invalid/skipped
--dry-run không mutate
```

### 2.2 User input qua CLI/API

CLI:

```bash
forgerust skills add \
  --scope global \
  --name forgerust-coder \
  --description "ForgeRust coding conventions" \
  --content-file ./SKILL.md
```

Project scope:

```bash
forgerust skills add \
  --project-id 42 \
  --name project-rust \
  --description "Project-specific Rust rules" \
  --content-file ./SKILL.md
```

API:

```text
POST /api/skills
PUT  /api/skills/{scope}/{slug}
```

Bắt buộc:

```text
explicit global/project scope
authentication/authorization
bounded request/content
UTF-8 validation
server-side checksum
frontmatter conflict policy
atomic skill/reference persistence
```

Không truyền content dài trực tiếp qua shell argument nếu có thể dùng file/stdin.

## 3. Phase sequence

### Phase 1 — Migration, model và repository

Mục tiêu: tạo persistent global/project skill catalog.

Deliverables:

```text
migrations/<timestamp>_create_skills.up.sql
migrations/<timestamp>_create_skills.down.sql
src/modules/skills/mod.rs
src/modules/skills/model.rs
src/modules/skills/error.rs
src/modules/skills/repository.rs
tests/skills_metadata.rs
```

Schema tối thiểu:

```text
skills:
  id
  project_id NULL
  slug/name/description
  source_path/source_scope
  version
  languages/tasks/triggers
  priority/precedence
  content/content_checksum
  status/source_revision
  timestamps

skill_references:
  id
  skill_id
  relative_path/title/content/content_checksum
  status/timestamps
```

Yêu cầu:

```text
project_id nullable
FK project_id -> projects(id) ON DELETE CASCADE
project_id NULL không bị cascade theo project
global và project slug/version unique đúng trên MariaDB
mọi repository query xử lý NULL bằng IS NULL
không secret fields
```

Phase 1 chưa cần parser, folder scan, CLI/API hay search production.

Acceptance:

```text
migration up/down
global/project insert/read
project isolation
cascade project row
global row survives project delete
unique scope behavior
repository project_id scope
```

### Phase 2 — Parser và folder scanner

Deliverables:

```text
src/modules/skills/parser.rs
src/modules/skills/scanner.rs
tests/skill_parser.rs
tests/skill_scanner.rs
```

Hỗ trợ:

```text
frontmatter name/description backward-compatible
optional version/languages/tasks/triggers/priority/precedence
Markdown headings
relative references
checksum
path/symlink/traversal guards
deterministic scan report
dry-run
```

Không ghi DB nếu parse/path/checksum validation thất bại.

### Phase 3 — Shared ingest service

Deliverables:

```text
src/modules/skills/ingest.rs
tests/skill_ingest.rs
```

Sources:

```text
Folder
Cli
Api
```

Service:

```text
resolve scope
-> validate/normalize
-> server checksum
-> compare existing
-> atomic upsert
-> replace references
-> stale/deleted lifecycle
-> result added/updated/unchanged/invalid
```

Parse failure không xóa active row cũ.

### Phase 4 — CLI ingest

Deliverables:

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/skills.rs
tests/skills_cli.rs
```

Commands:

```text
forgerust skills scan
forgerust skills add
```

CLI chỉ adapter; không SQL/parser/ranking riêng.

### Phase 5 — API ingest

Deliverables:

```text
src/modules/skills/handler.rs
src/modules/projects/mod.rs
tests/skills_api.rs
```

Endpoints:

```text
POST /api/skills
PUT /api/skills/{scope}/{slug}
```

Global skill cần admin/approved policy. Project skill cần project authorization. Path project ID không được bị body/query override.

### Phase 6 — Shared skill search

Deliverables:

```text
src/modules/tools/skill_search.rs
tests/skill_search.rs
```

Contract:

```rust
SkillSearchRequest {
    project_id: Option<u64>,
    query: String,
    language: Option<String>,
    task: Option<String>,
    limit: u16,
}
```

Semantics:

```text
None -> global only
Some(N) -> global + project N
```

Deterministic ranking:

```text
name/slug
triggers/tasks/languages
description
headings/reference titles
body/reference content
```

Stable sort:

```text
score DESC
precedence DESC
priority DESC
slug ASC
id ASC
```

### Phase 7 — Agent-facing adapters và lifecycle

Sau khi domain search ổn định:

```text
CLI skill search
HTTP GET /api/projects/{id}/skills/search
agent tool/adapter
```

Tất cả dùng:

```text
SkillSearchRequest -> skill_search::search -> SkillSearchResponse
```

Agent flow:

```text
xác định language/task
-> search skill
-> đọc skill/reference có checksum
-> code/review
```

## 4. Security và invariants

```text
đọc filesystem qua FileService/approved skill boundary
no path traversal/symlink escape
project A không đọc project B
global skill không bị project ingest overwrite
bounded content/query/limit/subprocess-like work
no secrets in DB/log/output
no stale/deleted skill như active
no code graph pollution
```

Skill content là instruction data có nguồn; không tự cấp authorization.

## 5. Validation strategy

Mỗi phase phải chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Phase 1 thêm:

```text
MariaDB migration up/down
foreign key/cascade
nullable unique semantics
```

Phase 4–5 thêm:

```text
CLI parser/output
HTTP auth/project scope
CLI/API parity
```

Không claim PASS từ compile-only evidence. Report phải tách:

```text
passed
failed
ignored
blocked
local validation
remote exact-SHA validation
```

## 6. Không làm trong plan đầu

```text
embedding
LLM query expansion
cross-language semantic search
MCP
skill vào code graph
FULLTEXT trước benchmark
automatic watcher/incremental ingest trước mutation contract
credential/secret persistence
```

## 7. Deliverables tổng

```text
docs/skills/skills-agents.md  # specification
docs/skills/plan.md           # implementation plan
docs/skills/phase-1/revision-1.md
```

Mỗi phase sau cần implementation report riêng, không đánh dấu capability PASS trước khi có test/evidence tương ứng.
