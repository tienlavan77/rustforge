# ForgeRust Skills cho Agent — Phase 2 / Revision 10
## Hướng dẫn đóng gói exact commit và remote verification sau `revision-9-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: đưa skill discovery implementation/tests vào một commit được ủy quyền, sau đó chạy remote CI đúng exact SHA.
>
> Trạng thái: LOCAL PASS / RELEASE PARTIAL / REMOTE NOT VERIFIED

## 1. Kết luận R9

R9 đã xác minh SHA được tham chiếu:

```text
febafe11c99ac465a5c70670cde413891a00e570
```

Nhưng SHA này **không chứa** skill discovery implementation/tests:

```text
src/modules/skills/agent.rs
src/modules/skills/load.rs
src/modules/tools/skill_search.rs
tests/skills_agent.rs
tests/skill_load.rs
```

Các file hiện chỉ tồn tại trong working tree dưới dạng untracked. Vì vậy:

```text
local working-tree evidence: PASS
exact release commit: NOT VERIFIED
remote CI: NOT RUN
release acceptance: PARTIAL
```

R9 không commit, không push và không chạy CI trên SHA khác. Đây là quyết định đúng vì không được claim remote evidence cho code chưa nằm trong commit.

## 2. Mục tiêu R10

R10 cần:

```text
1. audit các file skill discovery chưa được commit;
2. xác định chính xác implementation/test/report scope;
3. xin authorization trước commit/push outward-facing;
4. tạo commit chứa đầy đủ production code/tests cần thiết;
5. chạy local validation trên đúng working tree commit;
6. push branch nếu được phép;
7. chạy remote CI checkout exact SHA;
8. tạo report local/remote/release trung thực.
```

Không code thêm capability mới nếu audit xác nhận implementation hiện tại đúng. Không tạo commit giả chỉ để làm CI xanh.

## 3. Quy tắc bảo vệ working tree

Working tree có thể chứa các thay đổi tài liệu hoặc deletion không liên quan. Không dùng:

```bash
git add -A
git reset --hard
git clean -fd
```

nếu chưa kiểm tra đầy đủ, vì có thể stage hoặc xóa dữ liệu của user.

Trước khi stage:

```text
git status --short
git diff --stat
git diff -- src/modules/skills src/modules/tools tests
```

Chỉ stage file thật sự thuộc skill catalog/search implementation và tests. Không stage:

```text
secret/.env/token/key
.forgerust/tmp/BeautifulRust
generated output
unrelated search-code deletions
unrelated docs
```

Nếu cùng file chứa thay đổi unrelated, tách patch cẩn thận hoặc dừng để user xử lý; không destructive reset.

## 4. Scope commit tối thiểu

Audit các file đã được R9 nêu:

```text
src/modules/skills/agent.rs
src/modules/skills/load.rs
src/modules/tools/skill_search.rs
tests/skills_agent.rs
tests/skill_load.rs
```

Đồng thời audit dependencies/registration cần thiết:

```text
src/modules/skills/mod.rs
src/modules/tools/mod.rs
src/modules/skills/model.rs
src/modules/skills/repository.rs
src/modules/skills/ingest.rs
src/cli/* nếu skill search adapter thuộc scope
src/modules/projects/* nếu HTTP adapter thuộc scope
migrations/* nếu implementation cần schema mới
```

Chỉ đưa file có dependency production thực sự vào commit. Nếu docs R1–R10 cần được lưu cùng implementation, xác định rõ docs nào thuộc commit; không gom toàn bộ docs/deletions không liên quan.

## 5. Review trước commit

Kiểm tra:

```text
skill search chỉ trả active/current rows;
project_id NULL chỉ global;
project context chỉ global + project đó;
project khác không bị đọc;
project precedence deterministic;
search -> select -> load consistency;
selected skill thuộc result set;
checksum/revision/scope guards hoạt động;
reference/content limits bounded;
agent adapter không SQL/direct repository;
không external fetch;
runtime agent vẫn ghi DEFERRED;
Admin-only policy vẫn ghi DEFERRED membership;
```

Theo ForgeRust coder skill:

```text
module summary song ngữ;
doc comment song ngữ cho function/method/helper/test chạm tới;
project scope bind đầy đủ;
không bypass boundary;
```

## 6. Local validation trên scope sẽ commit

Chạy sau khi stage đúng scope và trước/sau commit:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi riêng:

```text
passed
failed
ignored
blocked
pre-existing warnings
exact working-tree state
```

Không claim exact-SHA evidence trước khi commit.

## 7. Commit/push authorization

Commit và push là outward-facing/hard-to-reverse actions. Chỉ thực hiện khi user đã ủy quyền rõ ràng.

Commit message phải kết thúc:

```text
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

Sau commit ghi:

```text
exact commit SHA
git show --stat --oneline HEAD
git status --short
```

Nếu chưa có authorization:

```text
không commit;
không push;
report release acceptance = PARTIAL;
```

## 8. Remote CI exact SHA

Sau khi commit/push được cho phép:

```text
remote branch phải trỏ commit SHA mới;
workflow checkout phải dùng exact SHA;
không dùng branch tip/SHA cha để claim;
MariaDB readiness phải được ghi;
skill suites + full all-targets phải chạy.
```

Commands tương đương:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skills_agent --no-fail-fast -- --test-threads=1
cargo test --test skill_load --no-fail-fast -- --test-threads=1
cargo test --test skill_search --no-fail-fast -- --test-threads=1
cargo test --test skills_api --no-fail-fast -- --test-threads=1
cargo test --test skills_cli --no-fail-fast -- --test-threads=1
cargo test --test skill_ingest --no-fail-fast -- --test-threads=1
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Remote report phải ghi:

```text
workflow/run ID
job ID
exact SHA checkout
runner/environment
MariaDB readiness/migration
skill test results
full validation
ignored/blocked tests
```

Không log credential, raw environment hoặc full skill content không cần thiết.

## 9. Acceptance R10

### Chưa commit được

```text
Skill Phase 2 / Revision 10: PARTIAL
Exact release commit: NOT VERIFIED
Remote CI: NOT RUN
```

### Đã commit nhưng chưa remote CI

```text
Skill discovery implementation: PASS committed SHA
Remote exact-SHA validation: NOT RUN
Release acceptance: PARTIAL
```

### Remote CI pass đúng SHA

```text
Skill Phase 2 / Revision 10: PASS remote exact SHA
Agent discovery domain: PASS remote
Search -> select -> load: PASS remote
Scope isolation: PASS remote
```

Vẫn giữ:

```text
runtime agent integration: DEFERRED
per-project membership authorization: DEFERRED
semantic extensions: DEFERRED
```

### Remote fail

```text
Remote exact-SHA validation: FAIL
Release acceptance: PARTIAL/BLOCKED tùy nguyên nhân
```

## 10. Deliverable

Sau commit/CI hoặc xác định blocker, tạo:

```text
docs/skills/phase-2/revision-10-rp.md
```

Report phải ghi:

```text
exact SHA
files included/excluded
local validation
commit/push result hoặc NOT RUN
remote workflow/run/job hoặc NOT RUN
MariaDB result
ignored/blocked/deferred status
local/remote/release acceptance
known limitations
```

Không sửa `revision-9-rp.md`; giữ nguyên historical evidence.
