# ForgeRust Skills cho Agent — Phase 1 / Revision 5
## Hoàn thiện CLI/API adapter sau `revision-4-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: đóng các khoảng trống R4 — HTTP authorization/integration evidence và production-quality global folder scan adapter.
>
> Nguồn: `revision-4-rp.md`, `revision-4.md`, `docs/skills/plan.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Kết luận R4

R4 đã có adapter code và targeted tests:

```text
CLI parser: 2 passed
HTTP API: 1 passed
skill_ingest: 2 passed
skill_parser: 3 passed
skill_scanner: 1 passed
skills_metadata: 1 passed
cargo fmt --check: PASS
cargo check --all-targets: PASS
```

Nhưng R4 chỉ được ghi:

```text
Skill catalog Phase 1 / Revision 4: PARTIAL local adapter implementation
Remote CI: NOT RUN
```

Khoảng trống cần đóng:

```text
full HTTP authorization/integration evidence
production-quality global folder scan adapter
full all-target validation sau final adapter changes
```

Không claim R4 PASS từ targeted parser/ingest tests hiện tại.

## 2. Mục tiêu R5

R5 cần chứng minh:

```text
CLI skills scan chạy được trên global folder thật theo approved filesystem boundary;
CLI skills add gọi shared ingest và dry-run đúng;
HTTP global/project authorization được test qua production route;
HTTP project/path/body scope conflict được reject;
CLI/API response và error semantics an toàn;
R1–R3 regression không fail;
full local validation được chạy sau final changes.
```

R5 chưa triển khai:

```text
skill search
agent adapter
embedding/LLM/MCP
watcher/incremental ingest
FULLTEXT
```

## 3. Audit trước khi code

Đọc production path:

```text
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/skills.rs
src/modules/skills/parser.rs
src/modules/skills/scanner.rs
src/modules/skills/ingest.rs
src/modules/skills/repository.rs
src/modules/skills/handler.rs
src/modules/projects/mod.rs
src/server/router.rs
src/app_state.rs
```

Đọc test hiện tại:

```text
tests/skills_cli.rs
tests/skills_api.rs
tests/skill_ingest.rs
tests/skill_parser.rs
tests/skill_scanner.rs
tests/skills_metadata.rs
```

Theo ForgeRust coder skill:

```text
CLI/HTTP là adapter mỏng;
không thêm SQL vào adapter;
mọi DB query bind scope/project identity;
filesystem đọc qua FileService/approved skill boundary;
module/function mới có bilingual documentation;
```

## 4. Global folder scan adapter

### 4.1 Contract

CLI:

```bash
forgerust skills scan \
  --root .agents/skills \
  --scope global \
  --dry-run \
  --json
```

Actual ingest:

```bash
forgerust skills scan \
  --root .agents/skills \
  --scope global \
  --json
```

Project scan:

```bash
forgerust skills scan \
  --root ./project-skills \
  --project-id 42 \
  --json
```

Không cho:

```text
--scope global cùng --project-id;
root tùy ý escape khỏi approved root;
scan `.git`, secret hoặc arbitrary sibling;
scan không giới hạn depth/file/bytes;
```

### 4.2 Flow

```text
parse args
-> validate mutually exclusive scope
-> resolve canonical allowed root
-> scanner discover/parse
-> map ParsedSkill -> SkillIngestRequest(source=Folder)
-> call shared ingest per skill
-> collect Added/Updated/Unchanged/Invalid
-> render deterministic summary
```

Một skill invalid không được làm mất các skill hợp lệ. Nếu persistence fail giữa batch:

```text
report từng skill đã thành công/thất bại;
không claim toàn bộ batch success;
không rollback giả filesystem;
```

Dry-run:

```text
scanner + parser chạy;
shared ingest không mutate DB;
output ghi planned outcomes;
```

Nếu current scanner chưa có capability dry-run report, bổ sung ở boundary scanner/adapter, không bypass parser.

### 4.3 Global source policy

Global skill folder không mặc định là arbitrary path. Cần chốt policy:

```text
configured approved global skill root
hoặc explicit root đã được host/admin authorize
```

Không dùng current project root để ngầm hiểu global skill root. Không cho project user sửa global catalog nếu không có global admin policy.

## 5. CLI `skills add` integration

Test qua production dispatcher/service, không chỉ Clap parser:

```text
add global skill -> project_id NULL;
add project skill -> project_id N;
dry-run -> DB unchanged;
same checksum -> Unchanged;
changed content -> Updated;
invalid metadata -> typed error;
content-file path escape -> reject;
JSON output không có raw DB/error secret;
```

Content input ưu tiên:

```text
--content-file
explicit stdin
```

Không log full content hoặc raw command line nếu có thể chứa dữ liệu nhạy cảm.

Nếu CLI metadata và frontmatter cùng tồn tại:

```text
conflict -> reject;
không silently chọn một bên.
```

## 6. HTTP authorization/integration

### 6.1 Global route

`POST /api/skills` với global scope cần:

```text
authenticated caller;
Admin hoặc global-skill management policy;
request body hợp lệ;
shared ingest service;
```

Test unauthorized/non-admin:

```text
reject trước ingest;
DB không thay đổi;
response không leak authorization internals.
```

### 6.2 Project route

Project skill request cần:

```text
caller authorized cho project N;
body project_id nếu có phải khớp path/context;
project không tồn tại -> typed not found;
project M không thể ghi project N.
```

Nếu route `/api/skills/{scope}/{slug}` không mang project ID, phải bảo đảm body scope/project được validate và authorization không dựa trên slug.

Nên cân nhắc route rõ hơn cho project scope:

```text
POST /api/projects/{id}/skills
PUT /api/projects/{id}/skills/{slug}
```

Nếu thêm route, giữ endpoint cũ chỉ khi compatibility contract rõ; không tạo hai semantics khác nhau.

### 6.3 Response/error

HTTP result cần map deterministic:

```text
201/200 -> Added/Updated/Unchanged theo contract;
400 -> malformed/invalid scope/metadata;
401 -> unauthenticated;
403 -> unauthorized;
404 -> project/skill not found;
409 -> scope/slug/version conflict;
413 -> content/reference limit;
500/503 -> repository failure đã redact.
```

Không trả:

```text
SQL query
connection string
raw database driver error
credential/token
full internal filesystem path nếu không cần
```

## 7. Tests bắt buộc

### Folder scan integration

```text
scan global fixture có nhiều skill -> ingest đúng project_id NULL;
scan project N -> chỉ ghi project N;
scan project N không ghi global/project M;
valid + invalid skill -> valid persisted, invalid reported;
dry-run -> database unchanged;
relative root/path escape -> reject;
limit depth/files/bytes -> bounded;
JSON/text result deterministic;
second scan unchanged -> Unchanged.
```

### CLI integration

```text
real dispatcher command scan;
real dispatcher command add;
global/project scope;
dry-run;
content-file;
invalid input;
project isolation;
secret-free output;
```

### HTTP integration

```text
admin global create/update;
non-admin global reject;
authorized project create/update;
unauthorized project reject;
path/body mismatch reject;
unknown project reject;
malformed/oversized body reject;
DB error mapped safely;
API result matches shared ingest outcome/checksum;
```

Không chỉ assert HTTP status; phải assert database unchanged khi authorization/validation fail.

## 8. Full validation

Sau final adapter changes, chạy:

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

Phải ghi rõ:

```text
full all-target execution sau final changes
ignored tests
blocked tests
pre-existing warnings
MariaDB setup
remote CI exact SHA hoặc NOT RUN
```

Không claim full local PASS vì các targeted checks cũ đều pass nếu chưa chạy lại `cargo test --all-targets` sau thay đổi cuối.

## 9. Acceptance R5

R5 chỉ PASS khi:

```text
global folder scan production path có integration evidence;
CLI scan/add production path pass;
HTTP auth/project scope pass;
dry-run không mutate;
valid/invalid batch semantics pass;
CLI/API dùng shared ingest;
R1–R3 regression pass;
full all-target validation sau final edit pass;
secret/path/project isolation pass.
```

Nếu adapter code vẫn thiếu HTTP auth/integration hoặc global scan evidence:

```text
Skill catalog R5: PARTIAL
```

Nếu test bị environment block:

```text
Skill catalog R5: BLOCKED hoặc PARTIAL
```

Không claim skill search/agent integration ở R5.

## 10. Handoff tiếp theo

Sau implementation tạo:

```text
docs/skills/phase-1/revision-5-rp.md
```

Nếu R5 PASS, chuyển sang Phase 6:

```text
src/modules/tools/skill_search.rs
tests/skill_search.rs
```

Skill search chỉ được đọc catalog `active` và giữ global/project precedence.
