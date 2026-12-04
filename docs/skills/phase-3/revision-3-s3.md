# ForgeRust Skills cho Agent — Phase 3 / Revision 3 / S3
## Hướng dẫn hoàn thiện production workflow và release evidence sau `revision-3-s2-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: chuyển source-loader hardening của S2 thành evidence đầy đủ qua agent/domain workflow, mở rộng regression coverage và chuẩn bị exact-SHA validation.
>
> Nguồn: `docs/skills/phase-3/revision-3-s2-rp.md`, `docs/skills/phase-3/revision-3-s2.md`, `docs/skills/phase-3/revision-3.md`.
>
> Trạng thái: S2 PASS local source boundary, READY FOR PRODUCTION-WORKFLOW VALIDATION

## 1. Kết luận S2

S2 đã chứng minh:

```text
Settings.global_skills_root <- FORGERUST_GLOBAL_SKILLS_ROOT;
global configured-root file load PASS;
traversal/absolute path PASS;
Unix symlink escape PASS;
project FileService regression PASS;
valid locator missing source -> checksum/stale error;
legacy projection fallback chỉ còn cho non-locator rows;
```

Evidence hiện có:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_source: PASS (4 tests)
skill_load: PASS (1 test)
Phase 3 remote CI: NOT RUN
```

Khoảng trống phải đóng trong S3:

```text
chưa có evidence đầy đủ search -> select -> load qua production agent workflow;
chưa chứng minh global references qua SkillLoadService/agent result;
chưa có mutation tests đầy đủ cho checksum/revision giữa search và load;
chưa có full relevant regression evidence sau S2;
chưa có exact-SHA remote CI evidence;
```

Không hạ tiêu chuẩn bằng cách gọi riêng helper hoặc chỉ gọi `GlobalSkillSourceLoader` rồi claim agent integration PASS.

## 2. Mục tiêu S3

Codex phải **code và test** các phần còn thiếu:

```text
AgentSkillWorkflow/SkillLoadService thực sự chọn source loader theo catalog scope;
search result identity được bind với skill_id, scope, checksum, revision;
global skill được load từ configured ForgeRust root qua production path;
project skill được load qua đúng project FileService;
references được trả trong SkillDocument bounded;
checksum/revision mutation trả stale/checksum/revision error;
source locator và authorization không bị caller override;
full local regression pass;
remote CI chạy trên exact commit chứa code nếu release evidence được yêu cầu.
```

Giữ nguyên phạm vi deferred:

```text
MCP, LLM, embedding, cross-language search;
external runtime agent framework;
per-project membership authorization;
automatic watcher/incremental skill cache;
loại bỏ legacy projection fallback bằng migration mới.
```

## 3. Audit implementation trước khi sửa

Đọc implementation hiện tại:

```text
src/modules/skills/agent.rs
src/modules/skills/agent_context.rs nếu tồn tại
src/modules/skills/agent_workflow.rs nếu tồn tại
src/modules/skills/load.rs
src/modules/skills/source_loader.rs
src/modules/skills/global_source.rs
src/modules/skills/project_source.rs
src/modules/skills/mod.rs
src/settings.rs hoặc config module tương ứng
tests/skill_source.rs
tests/skill_load.rs
tests/skills_agent.rs
tests/skills_agent_workflow.rs
```

Xác định bằng code thật:

```text
workflow production entrypoint;
search request/response type;
SkillLoadRequest và expected checksum/revision fields;
loader selector lấy scope từ catalog ở đâu;
SkillDocument/SkillUsageEvidence trả references thế nào;
Settings được bind vào AppState/service thế nào;
existing test fixture có thể tạo global root và project FileService ra sao.
```

Nếu tên file hoặc entrypoint khác, dùng abstraction hiện hữu tương đương và ghi chính xác trong report. Không tạo fake runtime agent.

## 4. Production global workflow test

Tạo temporary global root riêng:

```text
<global-root>/forgerust-coder/SKILL.md
<global-root>/forgerust-coder/references/invariants.md
```

Khởi tạo application/service bằng production construction path với:

```text
Settings.global_skills_root = Some(canonical temporary root)
```

Chuẩn bị catalog/ingest row global:

```text
project_id = NULL
source_scope = global
valid relative source_path
active status
content_checksum đúng bytes
source_revision đúng expected value
```

Gọi production workflow, không gọi private helper:

```text
AgentSkillContext(project_id = Some(project_a), trusted authorization)
-> skill search
-> deterministic first result
-> selected skill identity validation
-> SkillLoadService/load_selected
-> SkillDocument
-> SkillUsageEvidence
```

Assert:

```text
skill_id/scope/checksum/revision trong evidence khớp search result;
content là bytes từ global SKILL.md;
reference content là bytes từ global references;
project context A vẫn load được global skill theo policy hiện tại;
loader không dùng FileService(A) để đọc global source;
usage evidence không chứa secret/path ngoài contract.
```

Nếu workflow hiện tại chưa hỗ trợ configured global service injection, phải bổ sung wiring runtime-neutral; không đọc environment trực tiếp trong mỗi request.

## 5. Production project workflow test

Tạo hai project fixture A và B với source riêng:

```text
project A/.agents/skills/project-a/SKILL.md
project B/.agents/skills/project-b/SKILL.md
```

Catalog rows phải có:

```text
project_id = A -> project source path
project_id = B -> project source path
```

Gọi workflow với trusted context project A. Assert:

```text
search/load project A trả content của A;
project A không trả hoặc load content của B;
project A loader dùng FileService(A);
request không thể đổi project_id thành B;
source_scope của selected result không bị caller override;
project row không được load bởi GlobalSkillSourceLoader.
```

Gọi thêm context `project_id = None` và xác nhận contract hiện tại:

```text
None chỉ global skills;
None không trở thành unrestricted all-project;
```

## 6. Search-to-load stale guards

Bổ sung integration tests cho catalog mutation:

### Checksum mutation

```text
1. ingest global/project source;
2. search và giữ selected id/scope/checksum/revision;
3. sửa bytes SKILL.md trên source boundary;
4. gọi load bằng identity cũ;
5. nhận SkillChecksumMismatch hoặc typed stale equivalent;
6. không trả content mới dưới checksum cũ;
7. usage evidence không được phát hành như current.
```

### Revision mutation

```text
1. search với source_revision r1;
2. cập nhật catalog/source revision thành r2 theo repository contract;
3. load với expected r1;
4. nhận SkillRevisionMismatch/stale;
5. caller phải search lại, không được tự bỏ guard.
```

### Source deletion

```text
valid locator + source file bị xóa;
load trả source-not-found/stale/checksum error;
DB projection cũ không được dùng để che lỗi;
```

Các test phải đi qua public `load_selected`/workflow API. Unit test helper chỉ là bổ sung, không thay thế integration evidence.

## 7. References và bounds qua production path

Bổ sung assertions:

```text
include_references = true -> references trả đúng scope;
include_references = false -> không đọc/trả references;
reference_limit = 0/nhỏ -> behavior đúng contract;
reference count vượt giới hạn -> reject hoặc bounded result theo contract;
tổng bytes vượt giới hạn -> reject hoặc bounded result theo contract;
reference traversal/symlink escape -> reject;
reference missing/stale -> typed error/status rõ ràng;
reference cùng tên ở scope khác không được fallback.
```

Không coi việc `SKILL.md` load PASS là reference workflow PASS nếu production result không chứa hoặc không verify references.

## 8. Error contract và authorization

Kiểm tra lỗi ra ngoài service giữ distinction:

```text
GlobalSkillSourceUnavailable
SkillSourceNotFound/stale
SkillChecksumMismatch
SkillRevisionMismatch
SkillScopeMismatch
SkillNotActive
SkillContentLimitExceeded
SkillReferenceLimitExceeded
```

Không convert mọi lỗi thành `NoMatchingSkill`.

Kiểm tra caller không thể truyền:

```text
absolute root/path;
FileService của project khác;
source_scope tùy ý;
project_id tùy ý;
expected checksum/revision nhằm bỏ qua guard;
external URL.
```

Authorization hiện tại vẫn Admin-only nếu đó là contract repository. S3 chỉ kiểm tra scope binding, không triển khai membership mới.

## 9. Legacy projection fallback

Giữ compatibility behavior nhưng phải có production evidence cho ba loại row:

```text
legacy row không có usable source locator -> fallback được phép theo policy;
valid global locator + missing file -> source/stale error, không fallback;
valid project locator + checksum mismatch -> checksum/stale error, không fallback.
```

Report phải nêu:

```text
fallback condition;
source-of-truth condition;
error observed;
việc migration cleanup còn deferred.
```

Không xóa fallback hoặc thêm migration trong S3 nếu chưa có yêu cầu riêng và evidence migration.

## 10. Full local validation

Chạy các command target thực tế của repository:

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

Nếu target không tồn tại:

```text
không tạo test rỗng;
chạy target tương đương hiện hữu;
ghi NOT AVAILABLE và lý do trong report.
```

S3 phải ghi riêng:

```text
production workflow
source boundary
search-to-load stale guards
references/bounds
scope/authorization
legacy fallback
regression
passed/failed/ignored/blocked
```

## 11. Exact-SHA remote verification

Nếu repository release process yêu cầu remote evidence, sau khi code/test hoàn tất:

```text
commit implementation và tests trên branch theo workflow repository;
ghi exact commit SHA chứa code;
push/CI chỉ khi người dùng hoặc workflow đã authorize;
chạy workflow CI trên exact SHA;
đối chiếu workflow status và commit SHA;
không dùng branch name hoặc parent SHA thay cho implementation SHA.
```

Không tự commit/push nếu chưa được yêu cầu. Khi chưa chạy remote:

```text
Remote CI: NOT RUN
```

## 12. Deliverable report

Tạo:

```text
docs/skills/phase-3/revision-3-s3-rp.md
```

Report phải có:

```text
files changed
production global search -> select -> load evidence
production project search -> select -> load evidence
reference and bounds evidence
checksum/revision/source deletion evidence
scope/isolation/security evidence
legacy fallback evidence
local commands and exact results
remote exact SHA/workflow hoặc NOT RUN
external runtime agent = DEFERRED
per-project membership = DEFERRED
```

Không ghi PASS cho evidence chỉ được suy luận từ unit test hoặc chưa chạy.

## 13. Acceptance S3

S3 PASS local khi:

```text
configured Settings path được production service sử dụng;
global search -> select -> load trả content thật;
global references trả đúng scope và bounded;
project search -> select -> load qua đúng FileService;
project A không đọc project B;
selected identity/checksum/revision được bind;
checksum/revision/source deletion mutation bị reject;
valid locator không dùng DB fallback khi source stale/missing;
legacy fallback chỉ hoạt động cho compatibility rows;
full relevant local regression pass;
report evidence trung thực.
```

Nếu chỉ có source-loader unit tests:

```text
Source loader: PASS local
Production search-to-load: PARTIAL
Phase 3 / Revision 3 S3: PARTIAL
```

Nếu local production workflow pass nhưng remote chưa chạy:

```text
Phase 3 / Revision 3 S3: PASS local
Remote CI: NOT RUN
```
