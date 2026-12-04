# ForgeRust Skills cho Agent — Phase 4 / Revision 1
## CLI tự nhận diện project và scan skill global dùng chung

> Ngày: 2026-12-04
>
> Phạm vi: sửa CLI skill scan/search/add để project hiện tại tự resolve `project_id`, đồng thời triển khai global folder scan thật với `project_id = NULL`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Vấn đề hiện tại

Hiện CLI đang có hai lỗi về trải nghiệm và semantics:

```text
1. Đứng trong root project nhưng vẫn phải truyền --project-id.
2. `skills scan --scope global` chưa ingest global skill thật sự.
```

Code hiện tại của scan:

```text
--project-id bắt buộc;
FileService(project_id) dùng để đọc root;
ingest luôn dùng SkillScope::Project(id);
--scope global chỉ được validate/accept nhưng không tạo global row.
```

Vì vậy người dùng chạy:

```bash
forgerust skills scan \
  --scope global \
  --root /home/data/sites/rust-programs/forgerust/.agents/skills
```

không nhận được behavior mong muốn.

Mục tiêu semantics mới:

```text
project scan:
  đứng trong project root -> tự resolve project_id;
  --project-id vẫn được phép để override khi chạy ngoài root;
  ingest project_id = N.

global scan:
  --scope global -> scan approved global root;
  xác nhận trước khi mutate, trừ khi --yes/--non-interactive được dùng;
  ingest project_id = NULL;
  dùng chung cho mọi project ForgeRust quản lý.
```

## 2. CLI contract mới

### 2.1 Project scan tự nhận diện

Lệnh interactive/default:

```bash
cd /path/to/registered-project
forgerust skills scan \
  --root .agents/skills \
  --dry-run \
  --json
```

CLI phải:

```text
canonicalize current_dir;
lookup projects.root_path bằng canonical path;
nếu đúng một project -> dùng id đó;
nếu không có -> lỗi rõ ràng;
nếu nhiều project cùng root -> yêu cầu --project-id;
validate FileService(project_id) metadata trước khi scan.
```

Lệnh explicit ngoài project root vẫn hoạt động:

```bash
forgerust skills scan \
  --project-id 10 \
  --root .agents/skills \
  --dry-run \
  --json
```

Không tự chọn project gần nhất, không dùng slug/name/basename để đoán project.

### 2.2 Global scan

Lệnh preview bắt buộc:

```bash
forgerust skills scan \
  --scope global \
  --root /home/data/sites/rust-programs/forgerust/.agents/skills \
  --dry-run \
  --json
```

Lệnh mutate có confirmation:

```bash
forgerust skills scan \
  --scope global \
  --root /home/data/sites/rust-programs/forgerust/.agents/skills
```

CLI phải hiển thị:

```text
Global skill scan will update skills shared by all ForgeRust projects.
Root: <canonical-root>
Found: N, added: N, updated: N, unchanged: N, invalid: N, deleted: N
Continue? [y/N]
```

Automation/non-interactive:

```bash
forgerust skills scan \
  --scope global \
  --root /path/to/global-skills \
  --yes \
  --json
```

Đề xuất flag:

```rust
#[arg(long, default_value_t = false)]
yes: bool
```

Nếu repository đã có `--confirm`, `--force` hoặc convention tương đương thì dùng convention đó, không tạo flag trùng.

`--dry-run` không mutate và không cần confirmation.

## 3. Global source boundary

Global scan không được dùng `FileService` của một project bất kỳ. Phải dùng global source boundary đã có ở Phase 3:

```text
configured Settings.global_skills_root
GlobalSkillSourceLoader / approved global filesystem service
```

Có hai cách input root phải được phân biệt rõ:

### Recommended

```text
Settings.global_skills_root là approved root;
--root phải khớp canonical configured root;
không cho CLI scan arbitrary root rồi gắn nhãn global.
```

Nếu cần hỗ trợ `--root` để thao tác vận hành:

```text
canonicalize --root;
so sánh với Settings.global_skills_root;
khác root -> reject;
missing Settings.global_skills_root -> reject với remediation rõ.
```

Không được:

```text
lấy project FileService để scan global;
ghi source_path absolute vào DB;
gắn global scope cho file từ arbitrary path;
đọc `$HOME`/repository parent ngoài approved root;
cho request/agent override global root.
```

Canonical locator cần ghi:

```text
project_id = NULL
source_scope = global
source_path = path tương đối dưới global root
```

Ví dụ:

```text
root = /home/data/sites/rust-programs/forgerust/.agents/skills
skill file = .../rust-program/SKILL.md
source_path = rust-program/SKILL.md
```

Không ghi `source_path = /home/.../SKILL.md`.

## 4. Scanner abstraction

Scanner hiện tại phụ thuộc `FileService` và `project_id`. Không sửa global behavior bằng cách truyền fake project ID.

Tách abstraction hẹp, theo convention codebase:

```rust
trait SkillSourceReader {
    async fn list_files_recursive(&self, relative_root: &str) -> Result<...>;
    async fn read_file(&self, relative_path: &str) -> Result<...>;
}
```

Hoặc tạo implementation tương đương:

```text
ProjectSkillSourceReader -> FileService(project_id)
GlobalSkillSourceReader  -> approved configured global root
```

Scanner chung phải giữ:

```text
bounded depth/file count/bytes;
SKILL.md + references/*.md allowlist;
traversal rejection;
symlink escape rejection;
deterministic ordering;
parse errors per item;
dry-run no DB mutation.
```

Nếu trait async làm thay đổi quá nhiều code, có thể tách shared scan function nhận reader closure/service theo idiom hiện tại. Không thêm dependency lớn chỉ vì abstraction.

## 5. Shared ingest scope

`request_from_parsed` phải nhận scope được resolver xác định:

```text
project scan -> SkillScope::Project(project_id)
global scan  -> SkillScope::Global
```

Không hard-code:

```rust
SkillScope::Project(id)
```

cho mọi scan.

Global ingest phải tạo/ghi:

```text
skills.project_id = NULL
skills.source_scope = global
skills.source_path = relative locator dưới configured global root
skills.content_checksum = checksum file thật
```

Project ingest phải giữ:

```text
skills.project_id = N
skills.source_scope = project
skills.source_path = relative locator dưới project root
```

Kiểm tra ingest/repository unique semantics cho global scope bằng `IS NULL`; không để global scan tạo duplicate do NULL comparison sai.

## 6. Scan lifecycle và confirmation

### Dry run

```bash
forgerust skills scan --scope global --root ... --dry-run --json
```

Phải trả summary deterministic, tối thiểu:

```json
{
  "scope": "global",
  "project_id": null,
  "root": "<canonical approved root>",
  "skills": 1,
  "added": 1,
  "updated": 0,
  "unchanged": 0,
  "invalid": 0,
  "deleted": 0,
  "ingested": 0,
  "dry_run": true
}
```

JSON không được in prompt confirmation vào stdout. Nếu cần prompt, chỉ interactive text mode.

### Mutating scan

Trước khi gọi `ingest`:

```text
scan và validate toàn bộ fixture;
hiển thị summary;
confirmation;
user từ chối -> exit non-zero hoặc documented no-op, không mutate;
user đồng ý -> atomic ingest từng scope theo service;
parse/path failure không xóa active row cũ.
```

Với `--json` không có TTY:

```text
không tự assume yes;
reject với remediation: dùng --yes hoặc bỏ --json để xác nhận interactive.
```

`--yes` chỉ bỏ prompt, không bỏ validation/path/authorization.

## 7. Tự resolve current project

Tái sử dụng resolver hiện hữu ở `src/cli/commands/project.rs` nếu phù hợp, không copy logic thứ hai.

Resolver phải:

```text
explicit --project-id có precedence;
không có explicit ID -> canonical current_dir;
query exact root path, bounded result tối đa 2;
0 row -> lỗi: current directory is not a registered project;
1 row -> validate project metadata qua FileService;
>1 row -> lỗi ambiguity, yêu cầu --project-id;
```

Skill CLI cần dùng resolver này cho:

```text
skills scan project scope;
skills add project scope khi không truyền --project-id;
skills search project scope khi không truyền --project-id (nếu CLI contract hiện tại hỗ trợ).
```

Không bắt buộc thay đổi search/add trong cùng revision nếu scope đó đã có contract khác, nhưng report phải ghi rõ command nào đã được hỗ trợ.

Error remediation:

```text
Project ID is missing: run from a registered project root or pass --project-id.
Multiple projects share this root: pass --project-id.
```

## 8. Authorization và global confirmation

Global skill dùng chung tất cả project nên mutate phải có policy rõ:

```text
global scan chỉ admin/approved CLI actor;
`--yes` không bypass authorization;
project scan chỉ project scope được phép;
source skill content không tự cấp quyền;
```

Nếu CLI hiện chưa có caller identity/authorization framework đầy đủ:

```text
giữ policy hiện tại của CLI;
thêm confirmation + configured-root boundary;
ghi rõ membership authorization vẫn deferred;
không claim security authorization mới.
```

## 9. Tests bắt buộc

### Project auto-resolution

```text
cwd đúng một registered project -> scan không cần --project-id;
explicit project-id ngoài cwd -> vẫn scan đúng project;
cwd chưa đăng ký -> typed clear error;
nhiều project cùng canonical root -> yêu cầu --project-id;
metadata project ID mismatch -> reject;
```

### Global scan

```text
--scope global + configured root -> scan thành công;
mutating global scan tạo project_id NULL;
source_scope global và relative source_path đúng;
global skill search từ project A/B đều thấy skill;
project scan không ghi đè global cùng slug;
global scan không dùng FileService project A/B;
missing configured root -> reject rõ;
--root khác configured root -> reject;
absolute/traversal/symlink escape -> reject;
```

### Confirmation

```text
--dry-run không mutate;
interactive deny không mutate;
interactive accept mutate;
--yes mutate không prompt trong non-interactive mode;
JSON output deterministic và không lẫn prompt;
JSON non-interactive thiếu --yes -> reject;
```

### Regression

```text
existing project scan with --project-id;
existing parser/scanner/ingest tests;
source checksum/revision loading;
legacy projection policy;
CLI/API parity không bị thay đổi;
```

Test phải gọi CLI/production adapter, không chỉ gọi private resolver.

## 10. Files dự kiến

```text
src/cli/command.rs
src/cli/commands/skills.rs
src/cli/commands/project.rs       # reuse/export current resolver nếu cần
src/modules/skills/scanner.rs
src/modules/skills/ingest.rs      # locator/scope nếu cần
src/modules/skills/global_source.rs
src/modules/skills/mod.rs
```

Tests:

```text
tests/skills_cli.rs
tests/skill_scanner.rs
tests/skill_ingest.rs
tests/skills_search.rs hoặc target tương đương
```

Có thể thêm module config/authorization nếu codebase convention yêu cầu, nhưng không tạo global mutable state.

## 11. CLI examples sau implementation

### Project hiện tại tự nhận ID

```bash
cd /path/to/registered-project
forgerust skills scan \
  --root .agents/skills \
  --dry-run \
  --json
```

### Project explicit ID

```bash
forgerust skills scan \
  --project-id 10 \
  --root .agents/skills \
  --dry-run \
  --json
```

### Global preview

```bash
export FORGERUST_GLOBAL_SKILLS_ROOT=/home/data/sites/rust-programs/forgerust/.agents/skills

forgerust skills scan \
  --scope global \
  --root "$FORGERUST_GLOBAL_SKILLS_ROOT" \
  --dry-run \
  --json
```

### Global confirmed ingest

```bash
forgerust skills scan \
  --scope global \
  --root "$FORGERUST_GLOBAL_SKILLS_ROOT"
```

Automation:

```bash
forgerust skills scan \
  --scope global \
  --root "$FORGERUST_GLOBAL_SKILLS_ROOT" \
  --yes \
  --json
```

## 12. Validation và report

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Tạo report:

```text
docs/skills/phase-4/revision-1-rp.md
```

Report phải tách:

```text
project auto-resolution
explicit project scan regression
global scan configured-root
project_id NULL evidence
confirmation/dry-run/--yes
scope/path/security
CLI output/JSON
passed/failed/ignored/blocked
local validation
remote exact SHA hoặc NOT RUN
```

Không ghi global scan PASS nếu chỉ parser chạy hoặc chỉ `FORGERUST_GLOBAL_SKILLS_ROOT` được set. Phải chứng minh catalog row thật có:

```text
project_id = NULL
source_scope = global
relative source_path
```

## 13. Acceptance

Phase 4 / Revision 1 PASS local khi:

```text
đứng trong registered project không cần --project-id;
project ID được resolve exact từ canonical root;
ambiguity/unknown root lỗi rõ;
--scope global scan được global source thật;
global ingest tạo project_id NULL;
global source dùng chung được cho mọi project;
root global bị giới hạn bởi Settings.global_skills_root;
confirmation bắt buộc trước mutate interactive;
--dry-run không mutate;
--yes hoạt động cho automation;
existing project scan regression pass;
full local validation pass.
```

Nếu chỉ project auto-resolution pass mà global scan chưa có:

```text
Project auto-resolution: PASS
Global scan: NOT IMPLEMENTED/PARTIAL
Phase 4 / Revision 1: PARTIAL
```

Nếu cả hai pass local nhưng chưa CI:

```text
Phase 4 / Revision 1: PASS local
Remote exact-SHA: NOT RUN
```

## 14. Không làm trong Revision 1

```text
không thêm embedding/LLM/cross-language search;
không thêm watcher/incremental sync;
không dùng project ID giả để mô phỏng global;
không tự động commit/push;
không cho arbitrary global root;
không xóa legacy fallback khi chưa có migration evidence;
không đổi membership authorization contract.
```
