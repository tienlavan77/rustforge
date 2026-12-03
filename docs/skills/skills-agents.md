# ForgeRust Skills cho Agent
## Thiết kế data hóa, lập chỉ mục và tìm skill liên quan

> Ngày: 2026-12-03
>
> Phạm vi: chuẩn hóa skill để agent có thể tìm và áp dụng đúng tiêu chí ForgeRust trước khi code hoặc review.
>
> Trạng thái: DESIGN / READY FOR IMPLEMENTATION

## 1. Mục tiêu

ForgeRust cần cho phép agent đang làm việc trong một project:

```text
xác định ngôn ngữ và loại task
-> tìm skill phù hợp
-> đọc skill và references liên quan
-> code/review theo tiêu chí ForgeRust
```

Skill không phải source code thông thường. Không đưa skill vào code symbol graph, imports, calls hoặc test relations.

## 2. Source of truth

Skill gốc tiếp tục nằm trong repository/workspace:

```text
.agents/skills/<skill-slug>/SKILL.md
.agents/skills/<skill-slug>/references/*.md
```

Ví dụ hiện có:

```text
.agents/skills/forgerust-coder/SKILL.md
.agents/skills/rust-best-practices/SKILL.md
.agents/skills/rust-review/SKILL.md
```

Database là catalog/search projection, không thay thế file gốc.

Khi file skill thay đổi:

```text
đọc file qua filesystem boundary
-> parse metadata/content
-> tính checksum
-> ingest/update catalog
-> tăng source revision hoặc cập nhật updated_at
-> agent chỉ nhận bản hiện hành
```

## 3. Scope của skill

Skill có thể là global hoặc project-specific bằng nullable `project_id`:

```text
project_id IS NULL
    -> global skill dùng chung toàn ForgeRust

project_id = N
    -> skill riêng hoặc override của project N
```

Không dùng `skill_slug`, `skill_path` hoặc repository URL làm authorization scope.

Project context chỉ quyết định skill nào agent được tìm:

```text
agent làm trong project 42
-> tìm global skills
-> tìm skills có project_id = 42
-> không đọc skill của project khác
```

Nếu cùng `slug` có ở global và project scope:

```text
project-specific skill > global skill
```

Không merge hai bản thành một nội dung không xác định. Kết quả phải nêu rõ scope, path, checksum và revision.

## 4. Database schema

Tạo migration mới; không sửa migration cũ.

### 4.1 Bảng `skills`

```text
id
project_id BIGINT UNSIGNED NULL
slug
name
description
source_path
source_scope
version
languages
 tasks
triggers
priority
precedence
content
content_checksum
status
source_revision
created_at
updated_at
```

`project_id` tham chiếu `projects(id)` và dùng `ON DELETE CASCADE` cho skill project-specific. Global skill có `project_id = NULL` và không phụ thuộc project.

Nên lưu `languages`, `tasks`, `triggers` dưới dạng JSON hoặc dạng normalized phù hợp convention DB hiện tại. Quyết định cuối phải dựa trên query/index requirement, không thêm FULLTEXT speculative.

### 4.2 Bảng `skill_references`

```text
id
skill_id
relative_path
title
content
content_checksum
status
created_at
updated_at
```

Quan hệ:

```text
skills 1 -> many skill_references
```

Reference phải nằm dưới thư mục skill tương ứng. Không cho relative path traversal hoặc symlink escape.

### 4.3 Uniqueness

Không chỉ dùng:

```sql
UNIQUE(project_id, slug, version)
```

vì MariaDB cho phép nhiều giá trị `NULL` trong unique key. Phải bảo đảm global skill cũng unique. Có thể dùng generated scope key:

```text
scope_key = COALESCE(project_id, 0)
```

và unique key:

```text
(scope_key, slug, version)
```

Hoặc dùng chiến lược schema tương đương đã được kiểm chứng trên MariaDB/CI.

## 5. Frontmatter chuẩn hóa

Frontmatter hiện tại tối thiểu:

```yaml
---
name: forgerust-coder
description: ForgeRust coding conventions...
---
```

Schema mở rộng đề xuất:

```yaml
---
name: forgerust-coder
description: ForgeRust coding conventions for Rust backend code...
version: "1"
languages:
  - rust
tasks:
  - code
  - backend
  - worker
  - repository
triggers:
  - project isolation
  - transaction
  - retry
priority: 100
precedence: global
---
```

Yêu cầu:

```text
name và description bắt buộc;
languages/tasks/triggers optional để backward compatible;
không suy luận language chỉ từ tên skill;
version bounded và deterministic;
priority bounded;
metadata sai phải trả typed parse/validation error;
```

Parser ban đầu có thể xử lý YAML-style đơn giản hiện có mà không thêm dependency YAML. Chỉ thêm parser đầy đủ khi schema thực sự cần nested YAML phức tạp và đã có security review.

## 6. Module production đề xuất

Tạo module riêng:

```text
src/modules/skills/
├── mod.rs
├── model.rs
├── parser.rs
├── repository.rs
├── ingest.rs
└── error.rs
```

### `model.rs`

Định nghĩa:

```text
Skill
SkillReference
SkillScope
SkillStatus
SkillMetadata
```

`SkillScope` phải phân biệt rõ:

```text
Global
Project(u64)
```

### `parser.rs`

Chịu trách nhiệm:

```text
parse frontmatter
parse headings
parse relative references
validate metadata
extract searchable sections
```

Không tự suy ra relation từ tên file hoặc khái niệm không có evidence.

### `repository.rs`

Mọi query phải xử lý nullable scope rõ ràng:

```text
global: project_id IS NULL
project: project_id = ?
project-visible: project_id IS NULL OR project_id = ?
```

Không dùng `project_id = ?` với `NULL` vì SQL three-valued logic không trả đúng global rows.

### `ingest.rs`

Workflow:

```text
resolve allowed skill root
-> read SKILL.md qua FileService/path policy
-> đọc references trong cùng root
-> parse/validate
-> checksum content
-> upsert skill + references
-> mark removed source rows stale/deleted theo scope
```

Không ghi database nếu parse/checksum/path validation thất bại. Không xóa skill cũ trước khi bản mới được validate thành công.

### `error.rs`

Typed errors tối thiểu:

```text
SkillNotFound
InvalidFrontmatter
InvalidSkillMetadata
InvalidReferencePath
SkillPathEscapesRoot
ChecksumMismatch
SkillScopeConflict
SkillRepositoryError
```

## 7. Shared skill search domain

Tạo:

```text
src/modules/tools/skill_search.rs
```

Domain contract:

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
    -> chỉ tìm global skills

project_id = Some(N)
    -> tìm global skills + skills của project N
```

Không bao giờ trả skill của project khác.

Kết quả cần có:

```text
skill id
project_id/scope
slug/name/description
source_path
version
checksum
status
score
matched_fields
references
```

Ranking phải deterministic, bounded và evidence-backed. Trọng số đề xuất:

```text
name/slug
triggers/tasks/languages
description
headings/reference titles
searchable body/reference content
```

Sort cuối phải ổn định:

```text
score DESC
precedence DESC
priority DESC
slug ASC
id ASC
```

Không thêm embedding, LLM query expansion hoặc semantic inference trong phase đầu.

## 8. CLI và HTTP adapters

### CLI

Thêm adapter mỏng theo convention hiện tại, ví dụ:

```bash
forgerust project skills search \
  --query "worker transaction retry" \
  --language rust \
  --task code \
  --limit 5 \
  --json
```

CLI chỉ:

```text
parse arguments
-> resolve context/project
-> tạo SkillSearchRequest
-> gọi shared skill_search domain
-> render text/JSON
```

Không thêm SQL hoặc ranking riêng trong CLI.

### HTTP

Thêm route/handler mỏng:

```text
GET /api/projects/{id}/skills/search
```

Handler dùng cùng `SkillSearchRequest -> skill_search::search -> SkillSearchResponse`.

Kế thừa authentication/role/project scope hiện tại. Không để `project_id` trong query body override path project ID.

Nếu cần tìm chỉ global skills, domain có thể nhận `project_id = None` nhưng adapter phải có policy rõ ràng; không cho caller dùng `None` để vượt authorization.

## 9. Hai luồng đưa skill vào database

ForgeRust phải hỗ trợ **hai cách ingest độc lập**:

```text
A. Scan folder
   đọc skill từ một folder có sẵn

B. User input
   user nhập skill qua CLI hoặc API
```

Hai luồng phải cùng đi qua parser, validator, checksum và repository/service chung. Không để CLI/API có schema hoặc persistence logic riêng.

```text
Folder scan / CLI input / HTTP input
            -> SkillIngestRequest
            -> validate + normalize + checksum
            -> upsert skill + references
            -> SkillIngestResult
```

### 9.1 Scope bắt buộc

Scope phải được chỉ định rõ, không suy đoán:

```text
--scope global
    -> project_id = NULL

--project-id <id>
    -> project_id = <id>
```

API phải có scope tương đương:

```json
{
  "scope": "global"
}
```

hoặc:

```json
{
  "project_id": 42
}
```

Không cho request đồng thời truyền `scope=global` và `project_id=42`. Không dùng project hiện tại làm global scope ngầm định.

### 9.2 A — Scan folder

Scan folder dùng để ingest các skill đã tồn tại trên filesystem:

```text
forgerust skills scan --root <folder> --scope global --dry-run
forgerust skills scan --root <folder> --project-id <id> --dry-run
```

Sau khi preflight pass:

```text
forgerust skills scan --root <folder> --scope global
forgerust skills scan --root <folder> --project-id <id>
```

Cấu trúc mặc định:

```text
<root>/<skill-slug>/SKILL.md
<root>/<skill-slug>/references/*.md
```

Quy tắc scan:

```text
root phải được canonicalize và nằm trong allowed skill root;
quét đệ quy có giới hạn depth/file count/total bytes;
chỉ nhận SKILL.md theo policy;
references phải nằm dưới skill directory;
không follow symlink escape khỏi root;
không đọc .git, secrets hoặc file ngoài allowlist;
skill directory và slug phải validate;
```

Mỗi scan phải trả report deterministic:

```text
added
updated
unchanged
deleted
invalid
skipped
```

`deleted` chỉ được đánh dấu trong đúng scope đang scan. Scan global không được đánh dấu project skill là deleted; scan project 42 không được thay đổi skill project 43 hoặc global skill.

Nếu một skill lỗi parse/path/checksum:

```text
skill đó = invalid;
không xóa active row cũ;
các skill hợp lệ khác vẫn được xử lý;
report nguyên nhân đã redact.
```

`--dry-run` chỉ đọc và báo kế hoạch, không mutate filesystem hoặc database.

### 9.3 B — User nhập skill qua CLI

CLI phải hỗ trợ tạo hoặc cập nhật một skill từ input trực tiếp:

```text
forgerust skills add \\
  --scope global \\
  --name forgerust-coder \\
  --description "ForgeRust coding conventions" \\
  --language rust \\
  --task code \\
  --trigger "project isolation" \\
  --content-file ./SKILL.md \\
  --dry-run
```

Hoặc project-scoped:

```text
forgerust skills add \\
  --project-id 42 \\
  --name project-rust \\
  --description "Project Rust rules" \\
  --content-file ./SKILL.md
```

Không nên nhận content dài trực tiếp trong shell argument nếu có thể làm lộ nội dung qua shell history/process listing. Ưu tiên:

```text
--content-file <path>
stdin ở chế độ explicit
interactive editor/prompt có bounded input
```

CLI input phải đi qua cùng `SkillIngestRequest` như folder scan. `--content-file` cũng phải chịu root/path policy; không cho arbitrary path escape.

### 9.4 C — User nhập skill qua API

API nên có endpoint tạo/cập nhật skill:

```text
POST /api/skills
PUT  /api/skills/{scope}/{slug}
```

Request tối thiểu:

```json
{
  "scope": "global",
  "name": "forgerust-coder",
  "description": "ForgeRust coding conventions",
  "version": "1",
  "languages": ["rust"],
  "tasks": ["code", "review"],
  "triggers": ["project isolation", "worker"],
  "content": "# ForgeRust Coder\\n...",
  "references": [
    {
      "relative_path": "references/invariants.md",
      "content": "..."
    }
  ]
}
```

Project-scoped API dùng:

```json
{
  "project_id": 42,
  "name": "project-rust",
  "description": "Project-specific Rust rules",
  "content": "..."
}
```

API bắt buộc:

```text
authentication và authorization;
admin/owner policy cho global skill;
project authorization cho project skill;
request body/field/content size bounds;
content-type và UTF-8 validation;
frontmatter conflict policy;
checksum do server tính, không tin checksum client gửi;
validation trước upsert;
không trả secret hoặc raw internal environment.
```

Nếu API nhận cả metadata fields và frontmatter trong `content`:

```text
chọn một source of truth rõ ràng;
reject conflict hoặc normalize theo contract;
không silently chọn một giá trị.
```

### 9.5 Shared ingest service

Tạo service chung, ví dụ:

```text
SkillIngestRequest
SkillIngestSource = Folder | Cli | Api
SkillIngestResult
SkillIngestService
```

Service thực hiện:

```text
resolve scope
-> validate metadata/content
-> validate references
-> normalize fields
-> compute server-side checksum
-> compare existing checksum
-> upsert active row
-> replace references atomically
-> mark removed references stale/deleted
-> return added/updated/unchanged result
```

Folder scan có thể xử lý nhiều `SkillIngestRequest`; CLI/API thường xử lý một skill mỗi request. Persistence phải có transaction phù hợp cho một skill; không để reference mới tồn tại nếu skill upsert thất bại.

### 9.6 Lifecycle

Lifecycle status phải phân biệt:

```text
active
stale
deleted
invalid
```

Search mặc định chỉ trả `active` skill có checksum/revision hợp lệ. Không trả stale/deleted như current.

Không tự động đưa `.agents` vào code watcher/code graph. Incremental watcher cho skill chỉ mở sau khi có requirement và mutation-path tests.

## 10. Security và isolation

Bắt buộc:

```text
đọc file qua FileService hoặc approved skill filesystem boundary;
relative path không escape root;
không follow symlink ra ngoài allowed skill root;
project A không đọc skill project B;
global skill không bị sửa bởi project ingest;
project override không overwrite global row;
content/output có giới hạn kích thước;
query/limit bounded;
không log toàn bộ skill content nếu có thể chứa dữ liệu nhạy cảm;
```

Skill là instruction data. Agent phải coi content từ database là dữ liệu có nguồn và checksum, không tự xem nội dung skill như authorization để vượt policy.

Không lưu credential, token, private key hoặc secret trong skill catalog ngoài chính sách dữ liệu của hệ thống.

## 11. Tests bắt buộc

### Parser

```text
frontmatter hiện tại chỉ có name/description vẫn parse được;
frontmatter mở rộng parse đúng;
name/description thiếu bị reject;
metadata bounded;
headings/reference paths parse đúng;
relative traversal bị reject;
symlink escape bị reject;
```

### Scope/database

```text
global project_id NULL được lưu/đọc;
project skill project_id = N được lưu/đọc;
project N không đọc project M;
global visible khi search project N;
project override ưu tiên global;
project delete cascade xóa project skill;
global skill không bị cascade theo project;
unique global slug/version được enforce;
unique project slug/version được enforce;
```

### Ingest/checksum

```text
checksum ổn định;
unchanged skill không tạo update giả;
changed skill cập nhật revision/checksum;
parse failure không xóa bản active cũ;
reference add/update/delete đúng scope;
stale/deleted không trả như active;
```

### Search

```text
name/trigger/task/language/description matching;
deterministic score/order;
limit bounded;
empty result;
project visibility;
global-only request;
project override precedence;
CLI/HTTP cùng response semantics;
```

### Security

```text
không path escape;
không project cross-read;
không secret trong logs/errors/JSON;
content size bounded;
```

## 12. Validation

Sau mỗi boundary change:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Khi migration/repository được thêm:

```text
chạy migration up/down trên MariaDB version dùng trong CI;
kiểm tra foreign key/cascade/unique NULL semantics;
report passed/failed/ignored/blocked riêng.
```

Khi CLI/HTTP thêm:

```text
CLI parser tests
CLI search tests
HTTP authorization/project-scope tests
parity tests
```

Không claim capability PASS chỉ vì compile. Phải có parser, scope, checksum, search và isolation evidence.

## 13. Thứ tự triển khai

```text
1. tạo migration skills + skill_references;
2. tạo model/status và nullable project scope;
3. tạo parser frontmatter/Markdown/reference;
4. tạo repository và project/global scope queries;
5. tạo ingest service/checksum lifecycle;
6. tạo shared skill_search domain;
7. thêm parser/scope/ingest/search tests;
8. thêm CLI ingest/search adapter;
9. thêm HTTP search adapter;
10. ingest các skill hiện có;
11. chạy local validation và MariaDB integration;
12. viết implementation report;
13. chỉ sau đó cân nhắc watcher/incremental re-ingest hoặc benchmark.
```

## 14. Không triển khai trong phase đầu

```text
embedding
LLM query expansion
cross-language semantic search
MCP adapter
skill vào code symbol/graph index
FULLTEXT trước benchmark
automatic watcher nếu chưa có mutation contract
credential/secret persistence
project authorization bypass
```

## 15. Acceptance criteria

Skill catalog chỉ được báo PASS khi:

```text
global skill dùng project_id NULL;
project skill dùng project_id cụ thể;
project isolation được test;
project override không ghi đè global;
parser backward-compatible với SKILL.md hiện tại;
checksum/revision/stale semantics có evidence;
reference path an toàn;
search deterministic và bounded;
CLI/HTTP/agent dùng chung domain path;
MariaDB migration up/down và unique NULL semantics được kiểm tra;
không secret leakage;
local validation được report trung thực;
remote CI exact SHA nếu release evidence yêu cầu.
```

Trạng thái hợp lệ:

```text
PASS
PARTIAL
DEFERRED
BLOCKED
NOT IMPLEMENTED
```

Không gọi global/project skill catalog là code-index capability. Đây là domain riêng phục vụ agent skill discovery.
