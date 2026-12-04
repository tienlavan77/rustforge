# ForgeRust Skills — Phase 4 / Revision 2
## Hướng dẫn nghiệm thu CLI project auto-resolution và global scan sau R1

> Ngày: 2026-12-04
>
> Nguồn: `docs/skills/phase-4/revision-1-rp.md`.
>
> Trạng thái R1: PASS local, remote exact-SHA NOT RUN.
> Trạng thái R2: READY FOR ACCEPTANCE VERIFICATION.

## 1. Kết luận R1

R1 đã triển khai đúng hai capability:

```text
project scan không cần --project-id khi cwd là registered project;
global scan dùng Settings.global_skills_root;
global scan không dùng project FileService;
global ingest tạo project_id = NULL;
project ingest giữ project scope;
--dry-run không mutate;
--yes hỗ trợ non-interactive mutation;
root ngoài configured global root bị reject.
```

Evidence hiện có:

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
skills_cli: PASS (3)
skill_scanner: PASS (1)
cargo test --all-targets: PASS
Remote exact-SHA CI: NOT RUN
```

R2 không mở thêm capability mới. Mục tiêu là xác nhận CLI behavior bằng production binary và thu thập evidence release-level.

## 2. Có thể nghiệm thu chưa?

Có thể nghiệm thu local ngay:

```text
R1 đã có implementation và local regression PASS;
project auto-resolution đã có;
global scan configured-root đã có;
confirmation/dry-run/--yes đã có.
```

Chưa thể claim release/remote acceptance vì:

```text
remote exact-SHA CI chưa chạy;
report R1 chưa chứng minh live CLI invocation trên fixture đã đăng ký;
chưa có evidence rõ cho global catalog row project_id = NULL sau mutation;
chưa có full negative matrix qua binary cho unknown/ambiguous project root và global root boundary.
```

## 3. Yêu cầu Codex

Codex phải **chạy nghiệm thu và bổ sung code/test nếu coverage còn thiếu**, không chỉ audit.

Không được:

```text
chỉ đọc report rồi ghi PASS;
chỉ gọi private scanner helper rồi claim CLI PASS;
dùng project ID giả cho global;
đổi global root sang arbitrary path để làm test pass;
bỏ confirmation bằng cách tự assume yes;
```

Nếu test hiện tại đã bao phủ một case, chạy lại và ghi tên test/file cụ thể; không tạo test trùng.

## 4. Live CLI acceptance fixture

Dùng temporary registered project và temporary configured global root theo fixture convention hiện tại. Không mutate project thật hoặc database production.

### Project auto-resolution

Chuẩn bị:

```text
registered project root = <temporary-project>
<temporary-project>/.agents/skills/rust-program/SKILL.md
cwd = <temporary-project>
```

Chạy production binary:

```bash
cd <temporary-project>
forgerust skills scan \
  --root .agents/skills \
  --dry-run \
  --json
```

Assert:

```text
exit success;
project_id được resolve đúng từ canonical cwd;
JSON có project scope;
dry_run = true;
database không thay đổi.
```

Chạy mutation sau dry-run bằng confirmation hoặc `--yes`:

```bash
forgerust skills scan \
  --root .agents/skills \
  --yes \
  --json
```

Assert catalog:

```text
project_id = registered project ID;
source_scope = project;
source_path relative;
checksum đúng source file.
```

### Unknown/ambiguous cwd

Kiểm tra:

```text
cwd chưa đăng ký -> lỗi rõ, không scan và không mutate;
multiple projects cùng canonical root -> lỗi yêu cầu --project-id;
explicit --project-id vẫn hoạt động ngoài cwd;
metadata ID mismatch -> reject.
```

Không cần tạo production project trùng root nếu database fixture không hỗ trợ; khi đó chạy test repository tương đương và ghi `blocked` với lý do.

## 5. Live global scan acceptance

Chuẩn bị:

```text
FORGERUST_GLOBAL_SKILLS_ROOT=<temporary-global-root>
<temporary-global-root>/rust-program/SKILL.md
<temporary-global-root>/rust-program/references/invariants.md
```

Preview:

```bash
forgerust skills scan \
  --scope global \
  --root "$FORGERUST_GLOBAL_SKILLS_ROOT" \
  --dry-run \
  --json
```

Assert:

```text
exit success;
scope = global;
project_id = null trong output nếu contract expose field;
dry_run = true;
không có database mutation;
reference/invalid counts deterministic.
```

Mutation:

```bash
forgerust skills scan \
  --scope global \
  --root "$FORGERUST_GLOBAL_SKILLS_ROOT" \
  --yes \
  --json
```

Assert trực tiếp catalog:

```text
skills.project_id IS NULL;
skills.source_scope = global;
skills.source_path relative dưới global root;
không có project ID giả;
content_checksum đúng bytes;
reference rows thuộc global skill.
```

Sau đó search từ ít nhất hai project context khác nhau và xác nhận global skill được nhìn thấy theo policy hiện tại.

## 6. Confirmation và output

Kiểm tra:

```text
interactive mutation không có --yes -> hiển thị confirmation;
trả lời No -> không mutate;
trả lời Yes -> mutate đúng một lần;
non-interactive + --json không có --yes -> reject;
non-interactive + --json + --yes -> success;
--dry-run không hỏi confirmation và không mutate;
JSON stdout không chứa prompt text;
errors đi stderr/typed CLI contract theo convention.
```

Nếu môi trường test không có TTY, dùng test harness stdin/PTY hiện hữu; không claim interactive confirmation PASS chỉ từ code inspection.

## 7. Global root security matrix

Chạy qua CLI boundary:

```text
FORGERUST_GLOBAL_SKILLS_ROOT không set -> reject với remediation;
--root không tồn tại -> reject;
--root là file -> reject;
--root nằm ngoài configured root -> reject;
--root là child hợp lệ dưới configured root -> behavior theo contract, source_path vẫn relative;
absolute/traversal locator -> reject;
symlink escape -> reject/skip theo documented policy;
project FileService không được dùng cho global scan.
```

Nếu policy R1 yêu cầu `--root` khớp chính xác configured root, test phải assert exact-match rejection cho mọi path khác.

## 8. Scope conflict và overwrite

Bổ sung kiểm tra:

```text
global scan cùng slug với project skill không overwrite project row;
project scan cùng slug với global không overwrite global row;
project override được ranking/precedence theo existing contract;
global row vẫn project_id NULL sau project scan;
duplicate re-scan cùng checksum -> unchanged/idempotent;
modified source -> updated với checksum mới;
invalid source không xóa active row cũ.
```

Không thay đổi precedence policy trong R2 nếu chưa có yêu cầu riêng.

## 9. Validation

Chạy target thực tế:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skills_search --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu target không tồn tại:

```text
không tạo test rỗng;
chạy target tương đương;
ghi NOT AVAILABLE trong report.
```

Tách rõ:

```text
project auto-resolution
live global scan
project_id NULL persistence
confirmation/dry-run/--yes
root/path security
scope conflict/idempotency
passed/failed/ignored/blocked
```

## 10. Remote exact-SHA verification

Chỉ commit/push hoặc trigger CI khi đã được authorize.

Nếu được authorize:

```text
xác định exact commit SHA chứa implementation/tests;
chạy workflow trên exact SHA;
kiểm tra required jobs;
đối chiếu workflow SHA với implementation SHA;
ghi workflow/job URL hoặc ID trong report.
```

Nếu chưa:

```text
Remote exact-SHA CI: NOT RUN
Release acceptance: local only
```

Không dùng R1 local result hoặc workflow cũ làm remote evidence cho R2.

## 11. Deliverable

Tạo:

```text
docs/skills/phase-4/revision-2-rp.md
```

Report phải ghi:

```text
implementation changes, nếu có;
exact CLI commands đã chạy;
fixture root/project IDs;
project auto-resolution evidence;
global scan evidence;
DB project_id = NULL evidence;
confirmation/dry-run/--yes results;
negative/root/security results;
scope conflict/idempotency results;
local validation;
remote exact SHA/workflow hoặc NOT RUN;
```

## 12. Acceptance R2

### PASS local

```text
project cwd auto-resolve thành công;
explicit project scan regression pass;
global CLI scan tạo row project_id = NULL;
global skill dùng được từ nhiều project context;
configured root boundary pass;
confirmation/dry-run/--yes pass;
unknown/ambiguous scope errors rõ;
idempotent update và invalid preservation pass;
full relevant local suite pass.
```

### PASS remote

Chỉ ghi khi exact SHA chứa code được CI xác nhận thành công:

```text
Phase 4 / Revision 2: PASS remote exact SHA
```

Nếu chỉ local:

```text
Phase 4 / Revision 2: PASS local
Remote exact-SHA: NOT RUN
```

## 13. Không làm trong R2

```text
không thêm embedding/LLM/cross-language search;
không thêm watcher/incremental sync;
không thêm runtime agent;
không đổi membership authorization;
không dùng project ID giả cho global;
không tự động commit/push;
không sửa/xóa dữ liệu production.
```
