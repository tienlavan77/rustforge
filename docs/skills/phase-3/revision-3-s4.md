# ForgeRust Skills cho Agent — Phase 3 / Revision 3 / S4
## Hướng dẫn nghiệm thu thực tế và release verification sau `revision-3-s3-rp.md`

> Ngày: 2026-12-04
>
> Phạm vi: xác nhận implementation R3 S1–S3 có thể nghiệm thu bằng production-path test và remote exact-SHA evidence; không mở thêm capability mới.
>
> Nguồn: `docs/skills/phase-3/revision-3-s3-rp.md`, `docs/skills/phase-3/revision-3-s3.md`.
>
> Trạng thái: S3 PASS local, READY FOR ACCEPTANCE TESTING

## 1. Có thể nghiệm thu chưa?

Có thể bắt đầu nghiệm thu local ngay. S3 đã có evidence cho:

```text
global search -> select -> load: PASS local
project search -> select -> load: PASS local
global/project isolation: PASS local
checksum/revision/scope binding: PASS local
configured global root: PASS local
```

Nhưng chưa được gọi là release-verified hoàn toàn vì:

```text
Phase 3 remote CI exact SHA: NOT RUN
broader Phase 2 regression mới dựa trên workflow cũ;
race fixture cho source/reference mutation còn deferred;
per-project membership và external runtime agent vẫn deferred.
```

S4 phải phân biệt rõ:

```text
local production-path acceptance: có thể nghiệm thu;
remote exact-SHA acceptance: cần chạy CI trên commit chứa implementation;
external runtime-agent acceptance: chưa thể nghiệm thu vì framework chưa có.
```

Không dùng thiếu runtime agent framework để chặn nghiệm thu domain workflow đã có. Cũng không dùng local PASS để claim remote PASS.

## 2. Mục tiêu S4

Codex phải **code/test nếu còn thiếu, sau đó chạy nghiệm thu**, không chỉ viết report:

```text
xác nhận test gọi production entrypoint;
chạy full relevant local suite;
chạy smoke/integration flow với configured global root;
kiểm tra project FileService boundary bằng fixture A/B;
kiểm tra stale/checksum/source-not-found behavior;
kiểm tra no silent DB fallback;
đối chiếu exact commit SHA;
chạy remote CI nếu workflow/repository policy cho phép;
viết report acceptance trung thực.
```

Nếu mọi coverage đã tồn tại, S4 không cần thêm code chỉ để tăng số revision; tập trung chạy và thu thập evidence.

## 3. Preflight an toàn

Trước khi chạy:

```bash
git status --short
git diff --stat
cargo fmt --check
cargo check --all-targets
```

Không được:

```text
restart service production;
xóa/sửa database thật;
chạy ingest vào project thật nếu chưa có fixture/isolation;
đổi FORGERUST_GLOBAL_SKILLS_ROOT của deployment đang chạy;
push hoặc commit thay người dùng nếu chưa được authorize.
```

Dùng temporary directory/database fixture theo convention test hiện tại. Global root test phải nằm trong temporary directory riêng, không dùng `$HOME`, `/`, hoặc repository root làm approved global root.

## 4. Local acceptance matrix

Chạy đúng test targets tồn tại trong repository. Tối thiểu:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent_workflow --no-fail-fast -- --test-threads=1
cargo test --test skill_source --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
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
ghi NOT AVAILABLE và path/command thực tế trong report.
```

S4 report phải có số passed/failed/ignored/blocked cho từng target, không chỉ ghi PASS tổng quát.

## 5. Production-path smoke acceptance

Dùng test fixture hoặc local application construction path hiện hữu để chứng minh flow sau:

```text
Settings.global_skills_root = Some(temporary canonical root)
-> catalog global skill với project_id = NULL
-> AgentSkillContext/project context
-> skill search
-> deterministic selected result
-> discover_and_load / SkillLoadService
-> SkillDocument + SkillUsageEvidence
```

Assert tối thiểu:

```text
content đúng file global thật;
references đúng global skill directory;
source_scope/project_id đúng;
checksum/revision khớp evidence;
không đọc qua project FileService;
```

Project smoke:

```text
project A source -> context A -> search/load -> content A;
project B source -> context A không load được B;
context None chỉ thấy global theo contract hiện tại;
```

Nếu đây đã là test trong S3, không viết lại test; chạy lại và trích tên test/file vào report.

## 6. Negative acceptance và stale behavior

Bắt buộc xác nhận các case sau qua public service/workflow boundary:

```text
FORGERUST_GLOBAL_SKILLS_ROOT absent -> GlobalSkillSourceUnavailable;
valid global locator nhưng file missing -> source-not-found/stale/checksum error;
valid project locator nhưng file missing -> source-not-found/stale/checksum error;
file bytes đổi sau search -> checksum mismatch/stale;
revision đổi sau search -> revision mismatch/stale;
absolute/traversal locator -> reject;
symlink ra ngoài approved root -> reject;
project A request không override được project_id/source_scope;
valid locator không fallback DB projection content;
legacy row không có usable locator vẫn theo compatibility policy.
```

Kết quả phải chứng minh service không trả content cũ dưới checksum/revision evidence cũ.

## 7. Remote exact-SHA verification

Remote CI là phần còn thiếu để release acceptance. Chỉ thực hiện commit/push/CI nếu người dùng hoặc repository workflow đã authorize.

Trước remote:

```text
xác định commit SHA chứa toàn bộ S1–S4 implementation/tests;
đảm bảo working tree không có thay đổi ngoài scope;
ghi SHA chính xác;
```

Sau CI:

```text
workflow commit SHA == implementation SHA;
workflow status == success;
required jobs == success;
không dùng branch name, parent SHA hoặc workflow cũ làm evidence cho code mới;
```

Nếu chưa được authorize hoặc CI chưa chạy:

```text
Remote CI: NOT RUN
Release acceptance: local only
```

Không tự suy luận remote pass từ `cargo test` local.

## 8. Race/mutation limitation

S4 không bắt buộc xây filesystem snapshot/transaction mới. Ghi rõ:

```text
checksum/revision guard chống stale catalog evidence;
filesystem race giữa checksum và reference read chưa có atomic snapshot nếu repository chưa hỗ trợ;
đây là limitation đã biết, không claim race-free semantics;
```

Nếu muốn thêm fixture race, chỉ làm trong temporary fixture và không làm thay đổi production semantics. Không thêm watcher/cache hay database migration trong S4.

## 9. Report deliverable

Tạo:

```text
docs/skills/phase-3/revision-3-s4-rp.md
```

Report phải có các mục:

```text
exact implementation commit SHA hoặc working-tree-only;
local acceptance matrix;
production global smoke;
production project smoke;
negative/stale/error matrix;
legacy fallback behavior;
security/scope boundary;
known limitations;
remote workflow/job/SHA hoặc NOT RUN;
final acceptance status.
```

Dùng status chính xác:

```text
PASS local
PASS remote exact SHA
PARTIAL
BLOCKED
DEFERRED
NOT RUN
```

Không ghi `Phase 3 PASS` chung nếu remote chưa chạy; ghi rõ:

```text
Phase 3 / Revision 3 S4: PASS local
Remote exact-SHA verification: NOT RUN
```

## 10. Acceptance S4

S4 PASS local khi:

```text
S1–S3 local evidence chạy lại thành công;
production global/project search-to-load flow pass;
negative/stale/checksum/revision cases pass;
legacy fallback behavior đúng policy;
project/global isolation pass;
full relevant local regression pass;
report có command/result cụ thể.
```

S4 PASS remote chỉ khi:

```text
exact SHA chứa implementation được CI xác nhận;
required jobs success;
không có mismatch giữa SHA report và SHA workflow.
```

Runtime status vẫn:

```text
External runtime agent: DEFERRED
Per-project membership authorization: DEFERRED
MCP/LLM/embedding/cross-language: NOT IMPLEMENTED
```

## 11. Không làm trong S4

```text
không thêm semantic search;
không thêm MCP/LLM/embedding;
không tích hợp agent vendor;
không đổi Admin-only authorization;
không tự động commit/push;
không restart production;
không sửa/xóa dữ liệu thật;
không claim release remote nếu chỉ chạy local.
```
