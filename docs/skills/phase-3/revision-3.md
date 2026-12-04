# ForgeRust Skills cho Agent — Phase 3 / Revision 3
## Kế hoạch code source loader global/project cho Codex

> Ngày: 2026-12-03
>
> Phạm vi: khi agent tìm được skill, ForgeRust mở đúng file nguồn theo scope và trả metadata + content + references cho agent.
>
> Nguồn: `docs/skills/phase-3/revision-2.md`, `docs/skills/phase-3/revision-1-rp.md`, `docs/skills/phase-2/revision-10-rp.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: READY FOR IMPLEMENTATION

## 1. Xác định phase

Đây là **Phase 3 / Revision 3** của skill-agent work:

```text
Phase 1
  catalog, parser, scanner, ingest, CLI/API catalog input

Phase 2
  search, load, agent discovery domain contract

Phase 3 / R1
  runtime agent plan gate

Phase 3 / R2
  runtime-neutral discover -> select -> load workflow

Phase 3 / R3
  global/project source loader và trả content thật cho agent
```

R3 không phải semantic search mới. R3 giải quyết source boundary:

```text
global skill
  -> ForgeRust global skill root

project skill có project_id
  -> FileService của project tương ứng
```

## 2. Vấn đề phải giải quyết

Agent đang code ở project A không được tự đọc file skill trong repository ForgeRust bằng `FileService` của project A, vì filesystem boundary phải chặn truy cập ra ngoài project root.

Ngược lại, agent cũng không được tự ghép path hoặc tự đọc filesystem. ForgeRust phải mở file qua source loader đã chọn theo catalog metadata, verify checksum/revision, rồi trả content bounded cho agent.

Luồng bắt buộc:

```text
agent/project context
-> skill search metadata
-> chọn skill_id + scope + checksum + revision
-> SkillLoadService
-> chọn source loader theo scope
-> đọc source file đúng boundary
-> verify checksum/revision
-> đọc references đúng boundary
-> trả SkillDocument cho agent
```

## 3. Source of truth và database projection

File nguồn vẫn là source of truth:

```text
Global:
  <configured-forgerust-global-root>/.agents/skills/<slug>/SKILL.md

Project:
  <project-root>/.agents/skills/<slug>/SKILL.md
```

Database catalog lưu locator và evidence:

```text
skill_id
project_id NULL hoặc project ID
source_scope
source_path
slug/name/version
content_checksum
source_revision
status
```

Semantics:

```text
project_id IS NULL -> global source
project_id = N      -> project N source
```

Không dùng path, slug hoặc name làm scope/authorization. Không tin `source_path` do agent gửi; chỉ dùng locator đã lưu trong catalog sau khi validate.

## 4. Global source boundary

Tạo boundary riêng cho global skill, không dùng `FileService` của một project:

```text
src/modules/skills/global_source.rs
```

Global root phải được cấu hình bởi application/admin, ví dụ qua app settings hoặc approved configuration. Không nhận arbitrary global root từ agent, CLI caller không được quyền hoặc request body.

Yêu cầu:

```text
root được cấu hình rõ ràng;
canonicalize root trước khi đọc;
root phải tồn tại và là directory;
không follow symlink escape;
chỉ cho phép skill paths đã được catalog/validated;
chỉ đọc SKILL.md và references trong skill directory;
bounded file count/bytes/content;
không đọc .git, secret hoặc file ngoài skill root;
không fetch network/external URL;
```

Nếu global root chưa được cấu hình hoặc không đọc được:

```text
GlobalSkillSourceUnavailable
hoặc typed equivalent
```

Không fallback im lặng sang arbitrary project root.

## 5. Project source boundary

Project skill phải dùng `FileService`/approved project source service:

```text
src/modules/skills/project_source.rs
```

Loader nhận verified project scope:

```text
ProjectSkillSourceLoader::new(project_id, files)
```

Yêu cầu:

```text
project_id phải > 0;
project phải tồn tại/được resolve trước khi đọc;
source_path phải relative với project root;
không nhận absolute path;
không traversal;
không symlink escape;
FileService phải là boundary đọc file;
project A không đọc root/project B;
```

Không cho agent truyền `root_path`, absolute path hoặc một `FileService` của project khác.

## 6. Shared source loader contract

Tạo trait hoặc abstraction hẹp:

```rust
pub trait SkillSourceLoader {
    async fn load_skill_source(
        &self,
        source_path: &str,
        expected_checksum: &str,
        expected_revision: Option<&str>,
        include_references: bool,
        reference_limit: u16,
    ) -> Result<SkillDocument, SkillSourceError>;
}
```

Implementation:

```text
GlobalSkillSourceLoader
ProjectSkillSourceLoader
```

Selector:

```text
skill.project_id IS NULL
    -> GlobalSkillSourceLoader

skill.project_id = N
    -> ProjectSkillSourceLoader(FileService(project_id = N))
```

Không cho caller chọn loader bằng input tùy ý. Loader phải được chọn từ catalog scope đã đọc và authorization context.

Nếu codebase hiện tại không dùng async trait, dùng abstraction phù hợp convention hiện tại; không thêm dependency lớn chỉ cho trait.

## 7. SkillLoadService workflow

Cập nhật hoặc tạo:

```text
src/modules/skills/load.rs
src/modules/skills/agent.rs
src/modules/skills/source_loader.rs
```

Workflow:

```text
validate SkillLoadRequest
-> load catalog row bằng skill_id + scope
-> kiểm tra status = active
-> kiểm tra caller được phép đọc scope
-> chọn Global/Project source loader
-> resolve source_path từ catalog, không từ caller
-> đọc SKILL.md
-> tính checksum từ content thực tế
-> so expected_checksum và catalog checksum
-> kiểm tra source_revision nếu có contract
-> load references bounded trong cùng source root
-> verify reference checksum/evidence
-> trả SkillDocument
```

Nếu source file đã thay đổi sau ingest:

```text
checksum mismatch
-> không trả content như current
-> trả typed stale/checksum error
-> agent phải ingest lại hoặc search lại theo policy
```

Nếu source path không còn:

```text
SkillSourceNotFound hoặc stale/deleted typed result
```

Không trả content cũ từ database nếu contract R3 chọn file source là source of truth, trừ khi có explicit fallback policy được test riêng.

## 8. Database content projection policy

R3 phải chốt rõ database `skills.content` được dùng thế nào:

### Khuyến nghị

```text
Database content dùng cho search/index projection.
File source dùng để load content cuối cùng.
Checksum database phải khớp content file trước khi trả agent.
```

Nếu implementation hiện tại đang load từ database content, Codex phải:

```text
không tự chuyển behavior âm thầm;
đọc report/schema hiện tại;
chọn source-of-truth policy rõ;
thêm test checksum/source mismatch;
ghi policy trong implementation report.
```

Không trả đồng thời database content cũ và file content mới mà không nêu revision/evidence.

## 9. Reference loading

References phải được mở từ cùng source scope:

```text
Global skill
  -> global root/skill-dir/references/<relative-path>

Project skill
  -> project FileService/skill-dir/references/<relative-path>
```

Bắt buộc:

```text
relative_path phải thuộc catalog/reference row;
parent skill_id phải khớp;
parent project_id/scope phải khớp;
không ../ escape;
không absolute path;
không external URL fetch;
reference_limit bounded;
total reference bytes bounded;
checksum/reference revision verify nếu có;
```

Nếu một reference stale/missing:

```text
trả status/error rõ ràng;
không silently load reference cùng tên từ scope khác;
```

## 10. Agent workflow contract

Giữ workflow R2:

```text
AgentSkillContext
-> skill_search
-> selected skill_id/scope/checksum/revision
-> SkillLoadService
-> SkillDocument
-> SkillUsageEvidence
```

Agent không tự đọc file. Agent nhận response:

```json
{
  "skill_id": 12,
  "scope": "global",
  "project_id": null,
  "slug": "forgerust-coder",
  "source_scope": "forgerust_global",
  "source_path": ".agents/skills/forgerust-coder/SKILL.md",
  "version": "1",
  "checksum": "sha256:...",
  "source_revision": "r1",
  "content": "# ForgeRust Coder ...",
  "references": [
    {
      "relative_path": "references/forgerust-invariants.md",
      "checksum": "sha256:...",
      "content": "..."
    }
  ]
}
```

Project response tương tự nhưng:

```text
scope = project
project_id = N
source_scope = project
```

Không trả credential, raw environment hoặc unbounded content.

## 11. Files cần tạo/cập nhật

Dự kiến:

```text
src/modules/skills/source_loader.rs
src/modules/skills/global_source.rs
src/modules/skills/project_source.rs
src/modules/skills/load.rs
src/modules/skills/agent.rs
src/modules/skills/mod.rs
```

Tests:

```text
tests/skill_source.rs
tests/skill_load.rs
tests/skills_agent.rs
tests/skills_agent_workflow.rs
```

Có thể thêm app settings/config model nếu global root hiện chưa có configuration boundary, nhưng không đọc arbitrary env/request path không qua policy.

## 12. Tests bắt buộc

### Global source

```text
global catalog row project_id NULL -> chọn GlobalSkillSourceLoader;
global source file load thành công;
global references load đúng root;
global root chưa cấu hình -> typed unavailable;
global path traversal reject;
global symlink escape reject;
global root không đọc project file ngoài policy;
```

### Project source

```text
project N row -> chọn ProjectSkillSourceLoader;
project N load source thành công;
project N không đọc project M;
absolute/traversal path reject;
project root/symlink escape reject;
FileService boundary được dùng;
```

### Checksum/revision

```text
file content checksum đúng -> load pass;
file content changed -> checksum mismatch;
expected checksum sai -> reject;
revision mismatch -> typed stale/conflict;
active catalog nhưng source missing -> typed stale/not-found;
```

### Agent workflow

```text
search global -> load global content;
search project N -> load global/project N content;
search project N không load project M;
selected skill identity phải thuộc result set;
content/references trả bounded;
usage evidence chứa checksum/revision/scope;
```

### Security

```text
agent không truyền arbitrary root;
agent không tự đọc file;
không external fetch;
không secret trong output/error/log;
project_id scope không bị override;
```

## 13. Validation

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Report phải tách:

```text
global source loader
project source loader
checksum/revision
reference loading
agent workflow
scope/security
Phase 2 regression
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
runtime external integration = DEFERRED nếu chưa có framework
```

## 14. Acceptance R3

R3 chỉ PASS local khi:

```text
global skill được mở từ configured ForgeRust global root;
project skill được mở qua FileService project tương ứng;
agent không đọc filesystem trực tiếp;
source loader được chọn đúng theo catalog scope;
checksum/revision guard pass;
references đúng source root và bounded;
project/global isolation pass;
search -> load content workflow pass;
secret/path/network guards pass;
Phase 2 regression pass;
full local validation report trung thực.
```

Trạng thái riêng:

```text
Runtime-neutral source loading: PASS local
External runtime agent integration: DEFERRED nếu chưa có framework
Per-project membership authorization: DEFERRED
```

Nếu global root chưa có configuration/authorization boundary:

```text
Global source loading: BLOCKED hoặc PARTIAL
Project source loading: có thể PASS độc lập
Phase 3 / Revision 3: PARTIAL
```

Không claim global loading PASS bằng cách dùng `FileService` của một project khác.

## 15. Handoff

Sau khi Codex code và test tạo:

```text
docs/skills/phase-3/revision-3-rp.md
```

R3 không mở MCP, LLM, embedding, cross-language search hoặc per-project membership. Các capability đó cần contract riêng.
