# ForgeRust Skills cho Agent — Phase 3 / Revision 3 / S2
## Hướng dẫn hardening source loader sau `revision-3-s1-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: mở rộng evidence từ global root configuration và một real-file test thành production workflow coverage đầy đủ cho global/project source loading.
>
> Nguồn: `docs/skills/phase-3/revision-3-s1-rp.md`, `docs/skills/phase-3/revision-3-s1.md`, `docs/skills/phase-3/revision-3.md`.
>
> Trạng thái: PASS local source configuration, READY FOR HARDENING

## 1. Kết luận S1

S1 đã đóng gap configuration cơ bản:

```text
Settings.global_skills_root: Option<PathBuf>
FORGERUST_GLOBAL_SKILLS_ROOT được đọc qua application Settings
missing/invalid root -> explicit unavailable
configured temporary root -> real global SKILL.md load PASS
project source vẫn dùng selected project FileService
valid source locator nhưng source unavailable -> source/checksum error
```

Evidence hiện có:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skill_source: PASS (3 tests)
skill_load: PASS (1 test)
Phase 3 remote CI: NOT RUN
```

S1 chưa chứng minh đầy đủ:

```text
production SkillLoadService search -> select -> load với global file;
reference loading thật dưới global root;
project/global source isolation ở runtime workflow;
checksum/revision mutation giữa search và load;
symlink escape và source locator boundary ở application path;
legacy projection fallback không che source stale/missing;
full Phase 2/Phase 3 regression sau thay đổi config;
remote exact-SHA evidence.
```

## 2. Mục tiêu S2

Codex phải **code và test**, không chỉ audit/report, để chứng minh source loader hoạt động qua production domain workflow:

```text
search global -> select -> SkillLoadService -> đọc file thật;
search project -> load qua project FileService;
global references -> đọc đúng global scope;
project A không đọc project B;
source locator chỉ được lấy từ catalog đã validate;
checksum/revision mismatch trả typed stale/conflict;
missing source không fallback im lặng;
legacy projection fallback chỉ cho row legacy đã xác định;
content/reference limits vẫn enforced;
```

Không mở phạm vi sang:

```text
MCP
LLM/embedding
cross-language semantic search
external runtime agent
per-project membership authorization
automatic watcher/incremental cache
```

## 3. Đọc code trước khi sửa

Đọc implementation và tests hiện tại:

```text
src/settings.rs hoặc nơi định nghĩa Settings
src/modules/skills/source_loader.rs
src/modules/skills/global_source.rs
src/modules/skills/project_source.rs
src/modules/skills/load.rs
src/modules/skills/agent.rs
src/modules/skills/agent_workflow.rs nếu tồn tại
src/modules/skills/mod.rs
tests/skill_source.rs
tests/skill_load.rs
tests/skills_agent.rs
tests/skills_agent_workflow.rs
tests/skill_search.rs hoặc test tương đương
```

Xác định chính xác:

```text
Settings được tạo trong production AppState;
SkillLoadService chọn loader theo catalog row ở đâu;
references được resolve từ source_path nào;
source_revision được lưu/so sánh như thế nào;
projection fallback được phân biệt với valid file locator ra sao;
project FileService test fixture tạo root/project isolation thế nào.
```

Không đổi contract chỉ để làm test pass. Nếu tên module/test thực tế khác các path trên, dùng module hiện hữu tương đương và ghi rõ trong report.

## 4. Bắt buộc hoàn thiện global reference loading

Tạo temporary configured root với cấu trúc tối thiểu:

```text
<global-root>/demo/SKILL.md
<global-root>/demo/references/invariants.md
<global-root>/demo/references/usage.md
<global-root>/outside.md
```

Ingest/catalog row phải có locator global hợp lệ. Gọi production load path, không gọi chỉ helper đọc file.

Assert:

```text
project_id IS NULL;
source_scope = global;
SKILL.md content đúng bytes trên disk;
reference content đúng bytes trên disk;
reference parent skill/scope đúng;
reference_limit được áp dụng;
total reference bytes được bounded;
reference path không thể escape demo skill directory;
checksum của skill/reference được verify.
```

Nếu current schema chưa lưu reference checksum, vẫn phải verify parent scope/path và ghi rõ checksum limitation; không invent migration trong S2 nếu chưa cần.

## 5. Bắt buộc kiểm thử production search -> load workflow

Dùng workflow/domain API hiện hữu:

```text
AgentSkillContext hoặc trusted equivalent
-> skill_search
-> deterministic selected result
-> SkillLoadRequest từ result identity
-> SkillLoadService
-> SkillDocument + SkillUsageEvidence
```

Global case:

```text
project context A search query demo
-> tìm global demo skill theo policy hiện tại
-> load bằng skill_id + scope + expected checksum/revision
-> nhận content thật từ configured global root
```

Project case:

```text
project A có skill demo
-> search project A
-> load source bằng FileService(A)
-> nhận content thật của A
```

Isolation cases:

```text
project A không load locator của project B;
global loader không dùng FileService(A/B);
project loader không nhận global row;
project_id None không biến thành unrestricted all-project;
caller không override source_scope/project_id bằng request input.
```

Nếu production agent workflow chưa được nối với source loader, phải code phần domain-neutral wiring theo R2/R3; không claim PASS bằng unit test riêng của `GlobalSkillSourceLoader`.

## 6. Checksum/revision mutation tests

Bổ sung tests theo thứ tự:

```text
1. ingest/catalog file và lưu checksum/revision;
2. search trả checksum/revision;
3. sửa bytes SKILL.md sau search;
4. load bằng expected checksum cũ;
5. nhận typed SkillChecksumMismatch hoặc stale equivalent;
6. không trả content đã thay đổi dưới evidence cũ.
```

Revision case:

```text
catalog/source revision thay đổi giữa search và load;
expected_revision cũ;
load trả SkillRevisionMismatch/stale;
không silently bỏ qua revision guard.
```

Reference mutation:

```text
reference đổi hoặc biến mất;
load trả lỗi/status rõ ràng theo policy;
không đọc reference cùng tên từ project/global scope khác.
```

Không bắt buộc transactional snapshot filesystem trong S2 nếu repository chưa có contract đó. Phải ghi rõ race limitation nếu file đổi giữa các lần đọc.

## 7. Source locator và symlink hardening

Bổ sung coverage cho cả global và project path:

```text
absolute path -> reject;
../ traversal -> reject;
empty path -> reject;
path không phải SKILL.md -> reject;
skill path là directory -> reject;
symlink SKILL.md ra ngoài root -> reject;
symlink reference ra ngoài skill directory/root -> reject;
source_scope/project_id mismatch -> reject;
nonexistent valid locator -> typed not-found/stale;
```

Test phải chạy qua loader/service public boundary. Không chỉ test private path utility.

Nếu platform/filesystem không hỗ trợ symlink trong CI, test phải:

```text
skip có lý do rõ ràng;
hoặc dùng fixture capability detection;
không đánh dấu PASS giả.
```

Không dùng `canonicalize` mà bỏ qua kiểm tra canonical path vẫn nằm dưới approved root. Kiểm tra component boundary, không dùng string prefix đơn giản.

## 8. Legacy projection fallback policy

S1 xác nhận fallback compatibility vẫn tồn tại. S2 phải làm policy observable:

```text
legacy/API row không có usable source locator -> fallback được phép;
row có global/project source_scope + valid source_path -> file là source of truth;
valid locator nhưng file missing -> typed source-not-found/stale;
valid locator nhưng checksum mismatch -> typed checksum mismatch;
không fallback content cũ để che missing/mismatch;
```

Bổ sung test phân biệt ít nhất ba row:

```text
legacy projection row;
valid global file row;
valid project file row.
```

Nếu model hiện tại không có `source_kind`/`source_status`, không nhất thiết thêm migration; có thể chứng minh qua locator validity và test behavior. Report phải mô tả chính xác cơ chế phân biệt.

## 9. Giới hạn và secret safety

Bổ sung hoặc giữ coverage:

```text
SKILL.md quá content limit -> reject;
reference count quá limit -> reject/truncate theo contract;
total reference bytes quá limit -> reject/truncate theo contract;
path errors không lộ absolute host path nếu error contract cấm;
content/log không chứa environment secrets;
loader không fetch URL/network;
`.git`, private key và file ngoài approved root không được trả.
```

Không mở rộng global root thành toàn bộ home directory để test. Temporary root phải là directory riêng chứa fixture skill.

## 10. Configuration behavior phải nhất quán

Giữ contract S1:

```text
None -> global source unavailable;
Some(valid directory) -> canonical configured root;
invalid path -> explicit config/unavailable error;
project source không phụ thuộc global root.
```

Bổ sung kiểm thử:

```text
Settings từ production construction path truyền đúng vào AppState/SkillLoadService;
request body không thể override Settings.global_skills_root;
đổi env sau khi app khởi tạo không làm loader dùng root tùy ý nếu config đã được bind;
project load vẫn pass khi global root None;
global load không tự dùng current working directory.
```

Không tạo mutable global state hoặc đọc env trực tiếp trong từng request nếu application convention hiện tại đã bind Settings lúc startup.

## 11. Validation bắt buộc

Chạy formatter/compiler và các test có liên quan:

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

Nếu một test target không tồn tại, không tự tạo test rỗng để che thiếu coverage. Ghi command `NOT AVAILABLE` và chạy target tương đương hiện hữu.

## 12. Report S2 phải có evidence

Tạo:

```text
docs/skills/phase-3/revision-3-s2-rp.md
```

Report phải tách rõ:

```text
implementation files changed
production search -> select -> load evidence
global real-file and reference loading
project FileService loading
project/global isolation
checksum/revision mutation
source locator/symlink boundary
legacy projection fallback
content/reference limits
secret/network safety
passed/failed/ignored/blocked
cargo fmt/check/test result
remote CI exact SHA hoặc NOT RUN
external runtime agent = DEFERRED
per-project membership authorization = DEFERRED
```

Không ghi `PASS` cho test chưa chạy. Nếu chỉ local:

```text
Phase 3 / Revision 3 S2: PASS local
Remote CI: NOT RUN
```

## 13. Acceptance S2

S2 chỉ PASS local khi:

```text
S1 configuration path vẫn pass;
global production load trả file content thật;
global references load đúng scope và bounded;
project production load dùng FileService tương ứng;
search -> select -> load identity guard pass;
checksum/revision mutation bị reject;
missing/stale source không bị DB fallback che;
locator/traversal/symlink boundary pass;
project/global isolation pass;
full relevant regression pass;
report có evidence trung thực.
```

Nếu chỉ có global loader unit test nhưng chưa có production SkillLoadService/agent workflow evidence:

```text
Global source loader: PASS unit/local
Production global skill loading: PARTIAL
Phase 3 / Revision 3 S2: PARTIAL
```

Nếu full local pass nhưng remote chưa chạy:

```text
Phase 3 / Revision 3 S2: PASS local
Remote CI: NOT RUN
```

## 14. Không làm trong S2

```text
không thêm MCP/LLM/embedding;
không tích hợp runtime agent vendor;
không thêm auto watcher/index cache;
không đổi authorization Admin-only thành membership;
không xóa projection fallback nếu chưa có migration evidence;
không commit/push thay người dùng;
```
