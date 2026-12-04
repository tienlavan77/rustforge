# ForgeRust Skills cho Agent — Phase 3 / Revision 3 / S1
## Hướng dẫn hoàn thiện global source loading sau `revision-3-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: đóng trạng thái `Global source loading: PARTIAL` bằng configured global skill root, authorization boundary và integration tests thực tế.
>
> Nguồn: `docs/skills/phase-3/revision-3-rp.md`, `docs/skills/phase-3/revision-3.md`.
>
> Trạng thái: PARTIAL -> READY FOR IMPLEMENTATION

## 1. Kết luận Revision 3

R3 đã triển khai:

```text
skills::source_loader
GlobalSkillSourceLoader
ProjectSkillSourceLoader
project FileService boundary
configured global root validation
source checksum verification
active/checksum/revision/content/reference guards
```

Nhưng acceptance còn:

```text
Runtime-neutral source loading: PASS local
Project source boundary: PASS local contract
Global source loading: PARTIAL
Agent runtime integration: DEFERRED
Phase 3 / Revision 3: PARTIAL
Remote CI: NOT RUN
```

Nguyên nhân:

```text
FORGERUST_GLOBAL_SKILLS_ROOT chưa có trong default environment;
chưa có evidence global loader đọc source file thật từ configured root;
DB projection fallback vẫn còn cho legacy/API fixture.
```

Không được đánh dấu global loading PASS chỉ bằng cách đặt tạm environment trong một unit test nếu chưa chứng minh production configuration path.

## 2. Mục tiêu S1

S1 phải hoàn thiện global source configuration và kiểm thử:

```text
application đọc global skill root từ config chính thức;
config được validate/canonicalize trước khi runtime dùng;
GlobalSkillSourceLoader đọc SKILL.md thật từ root đã cấu hình;
references được đọc đúng global root;
agent/source loader không nhận arbitrary root từ request;
missing/invalid config trả typed error;
production path không fallback im lặng sang project root;
legacy DB projection fallback giữ behavior đã document hoặc có migration plan rõ;
```

## 3. Audit trước khi code

Đọc các configuration/app state conventions hiện tại:

```text
src/app_state.rs
src/config/* nếu tồn tại
src/settings/* nếu tồn tại
src/modules/skills/source_loader.rs
src/modules/skills/global_source.rs
src/modules/skills/project_source.rs
src/modules/skills/load.rs
src/modules/skills/agent.rs
tests/skill_source.rs
tests/skill_load.rs
```

Xác định:

```text
app settings được load/validate ở đâu;
AppState truyền config/service thế nào;
config test fixture được tạo thế nào;
FileService/project root policy hiện tại;
source_path catalog canonical format;
DB fallback được kích hoạt trong trường hợp nào.
```

Không tự tạo một config singleton/global mutable chỉ để pass test. Dùng app settings/dependency injection convention hiện tại.

## 4. Global root configuration contract

Bổ sung setting tương đương:

```text
forgerust_global_skills_root: Option<PathBuf>
```

Tên field/env có thể theo convention hiện tại, nhưng semantics phải rõ:

```text
None -> global source unavailable
Some(path) -> canonicalized approved global skill root
```

Configuration validation:

```text
path không rỗng;
canonicalize thành công;
path tồn tại;
path là directory;
root được allow theo application policy;
không follow symlink root ra ngoài policy;
không nhận path từ agent request/body;
```

Nếu setting bắt buộc trong deployment production, startup có thể fail-fast với typed configuration error. Nếu optional để tương thích hiện tại:

```text
startup vẫn chạy;
global load trả GlobalSkillSourceUnavailable;
project skill loading không bị ảnh hưởng;
```

Chọn một behavior và ghi vào config contract/test, không để behavior ngầm định.

## 5. Source locator contract

Canonical source locator trong catalog phải phân biệt:

```text
source_scope = global
source_path = relative path dưới global root

source_scope = project
source_path = relative path dưới project root
```

Không lưu absolute path của host làm locator portable hoặc để agent kiểm soát.

Loader phải reject:

```text
absolute source_path
../ traversal
empty locator
source_scope/project_id conflict
source_path không kết thúc/resolve thành SKILL.md theo policy
symlink escape
```

Ví dụ hợp lệ:

```text
source_scope = global
source_path = .agents/skills/forgerust-coder/SKILL.md
```

Hoặc nếu global root đã trỏ trực tiếp vào `.agents/skills`:

```text
source_scope = global
source_path = forgerust-coder/SKILL.md
```

Chỉ chọn một canonical convention cho production và test; không support hai semantics mơ hồ nếu không có normalization rõ.

## 6. Global loader production flow

Flow bắt buộc:

```text
load catalog row bằng skill_id + scope
-> verify project_id IS NULL/source_scope=global
-> lấy configured global root từ AppState/config
-> resolve relative source_path dưới root
-> lstat/canonicalize và kiểm tra confinement
-> đọc SKILL.md qua GlobalSkillSourceLoader
-> bounded bytes
-> tính checksum thực tế
-> so catalog/expected checksum
-> kiểm tra revision nếu có
-> đọc references cùng skill directory
-> trả SkillDocument
```

Global loader không được:

```text
dùng FileService của project bất kỳ;
nhận root từ agent;
fallback sang current project root;
đọc arbitrary absolute path;
fetch network;
đọc private/secret files ngoài allowlist.
```

## 7. Legacy/API projection fallback

R3 đang giữ fallback cho catalog row legacy/API khi source file không có. S1 phải làm rõ:

```text
fallback chỉ xảy ra khi row được đánh dấu source unavailable/legacy rõ ràng;
fallback không được áp dụng cho row có source_scope + source_path hợp lệ nhưng file bị mất;
row source locator hợp lệ nhưng file missing -> stale/not-found error;
không dùng DB content cũ để che source checksum mismatch;
```

Thêm field/source status nếu cần:

```text
source_kind = file|projection
source_status = available|legacy|missing|stale
```

Không tự đổi schema nếu chưa cần; có thể dùng model/repository policy hiện tại, nhưng phải có test phân biệt.

Mục tiêu dài hạn:

```text
ingest mới luôn lưu canonical source locator;
legacy/API fixture được migrate/re-ingest;
sau migration evidence, loại bỏ projection fallback.
```

Nếu chưa thể loại fallback trong S1, report phải ghi:

```text
Global file source: PASS
Legacy projection fallback: compatibility/deferred cleanup
```

## 8. Tests bắt buộc

### Configuration

```text
missing global root -> typed GlobalSkillSourceUnavailable;
empty path -> reject;
nonexistent root -> reject/unavailable theo contract;
file thay vì directory -> reject;
canonical root hợp lệ -> loader tạo được;
config không bị agent request override.
```

### Real global file load

Dùng temporary configured global root, không dùng project FileService:

```text
<global-root>/forgerust-coder/SKILL.md
<global-root>/forgerust-coder/references/invariants.md
```

Assert:

```text
catalog global row project_id NULL;
GlobalSkillSourceLoader đọc đúng SKILL.md;
content trả đúng;
reference trả đúng;
checksum khớp bytes thật;
source_scope = global;
project context A/B đều có thể đọc global theo policy.
```

### Boundary/security

```text
absolute source path -> reject;
../ traversal -> reject;
symlink ra ngoài global root -> reject;
project source row không được global loader đọc;
global row không dùng ProjectSkillSourceLoader;
missing file có locator hợp lệ -> stale/not-found;
checksum file đổi -> mismatch;
external URL không fetch;
```

### Legacy fallback

```text
legacy/API row không có valid source locator -> fallback chỉ theo policy;
row có valid locator nhưng file missing -> không fallback im lặng;
source checksum mismatch -> reject/stale;
fallback output ghi rõ source kind/status nếu contract hỗ trợ.
```

Không dùng một test env tạm rồi claim production config nếu AppState không thật sự nhận setting qua production construction path.

## 9. Validation

Chạy:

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
configuration
real global source load
project source regression
checksum/revision
reference load
legacy fallback
security/isolation
passed
failed
ignored
blocked
local validation
remote CI exact SHA hoặc NOT RUN
```

## 10. Acceptance S1

S1 chỉ PASS khi:

```text
production configuration path tồn tại;
global root được validate/canonicalize;
global file load thật pass;
references global load đúng;
project source vẫn dùng FileService;
source locator scope không nhầm;
path/symlink boundary pass;
checksum/revision guard pass;
legacy fallback không che stale/mismatch;
Phase 2/Phase 3 regression pass;
full local validation report trung thực.
```

Nếu project loader PASS nhưng global root chưa config/real load chưa có:

```text
Global source loading: PARTIAL/BLOCKED
Phase 3 / Revision 3 S1: PARTIAL
```

Nếu global loader và project loader pass local:

```text
Runtime-neutral source loading: PASS local
Global source: PASS local
Project source: PASS local
External runtime agent: DEFERRED
```

## 11. Deliverable

Sau khi Codex code/test tạo:

```text
docs/skills/phase-3/revision-3-s1-rp.md
```

Không sửa report R3 lịch sử. S1 phải ghi evidence riêng cho global configuration/source loading và nêu rõ legacy fallback status.
