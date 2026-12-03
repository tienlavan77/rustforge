# ForgeRust Skills cho Agent — Phase 2 / Revision 9
## Hướng dẫn tiếp theo sau `revision-8-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: hoàn tất remote exact-SHA verification cho skill discovery domain, hoặc ghi rõ release limitation; không mở rộng semantic/runtime capability.
>
> Nguồn: `docs/skills/phase-2/revision-8-rp.md`, `docs/skills/phase-2/revision-8.md`, `docs/skills/skills-agents.md`.
>
> Trạng thái: PASS local / REMOTE NOT VERIFIED / READY FOR REMOTE VERIFICATION

## 1. Kết luận R8

R8 đã audit production domain mà không cần sửa code:

```text
server-bound context -> shared search -> selected skill_id -> verified load: PASS
None context = global-only: PASS
project context = global + project only: PASS
selected skill phải thuộc search result: PASS
status/checksum/revision/content/reference guards: PASS
agent adapter không SQL/direct repository/external fetch: PASS
semantic extension không thêm: PASS
```

Evidence:

```text
exact local tree SHA inspected: febafe11c99ac465a5c70670cde413891a00e570
cargo fmt --check: PASS
cargo check --all-targets: PASS
R7 full all-target validation: PASS
remote CI exact-SHA: NOT RUN
```

Trạng thái:

```text
Skill Phase 2 / Revision 8: PASS local release verification
Agent discovery domain contract: PASS
Search -> select -> load consistency: PASS
Scope isolation: PASS
Runtime agent integration: DEFERRED
Per-project membership authorization: DEFERRED
Semantic extensions/MCP/LLM/embedding: DEFERRED
Remote CI: NOT RUN
```

## 2. Mục tiêu R9

R9 là remote verification/reporting revision:

```text
xác nhận exact commit SHA đã chứa implementation;
chạy CI trên exact SHA;
kiểm tra skill suites và full validation;
phân loại ignored/blocked tests;
không dùng branch tip hoặc SHA khác làm evidence;
ghi local/remote/release status riêng.
```

Không cần code production mới nếu exact SHA audit không phát hiện thiếu hoặc regression.

## 3. Exact SHA audit

Trước remote CI, xác nhận:

```text
commit SHA: febafe11c99ac465a5c70670cde413891a00e570
implementation và tests tồn tại trong SHA;
workflow checkout đúng SHA;
MariaDB/migration fixture sẵn sàng;
CI không in secret/raw environment.
```

Nếu working tree đã có thay đổi production sau SHA này:

```text
không dùng R8 evidence cho thay đổi mới;
chạy local validation lại;
tạo exact SHA mới theo authorization;
report SHA mới riêng.
```

Không tự commit/push chỉ để tạo remote evidence nếu chưa có authorization.

## 4. Remote CI commands

Workflow exact SHA cần chạy tối thiểu:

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
job ID nếu có
exact SHA checkout
runner/environment
MariaDB readiness/migration result
skill test results
full all-target result
ignored/blocked tests
warnings
```

Không ghi:

```text
DB password
CI token
raw environment
full private skill content nếu không cần
```

## 5. Ignored/deferred classification

Giữ phân biệt:

```text
runtime agent integration: DEFERRED — không có runtime framework
per-project membership: DEFERRED — Admin-only policy hiện tại
semantic extensions: DEFERRED
```

Các test ignored graph migration/worker relation không được đổi thành PASS. Phải ghi:

```text
ignored
blocked
out of current scope
```

và xác định chúng có ảnh hưởng release policy hay chỉ không thuộc skill discovery capability.

## 6. Nếu remote CI pass

Có thể ghi:

```text
Skill Phase 2 / Revision 9: PASS remote exact SHA
Agent discovery domain: PASS remote
Search -> select -> load: PASS remote
Scope isolation: PASS remote
```

Nhưng vẫn giữ:

```text
runtime agent integration: DEFERRED
per-project membership authorization: DEFERRED
semantic extensions: DEFERRED
```

Không gọi đây là runtime agent execution.

## 7. Nếu remote CI chưa chạy hoặc fail

Nếu chưa chạy:

```text
Skill Phase 2 / Revision 9: PASS local / remote NOT VERIFIED
Release acceptance: PARTIAL
```

Nếu CI fail:

```text
Remote exact-SHA validation: FAIL
Skill Phase 2 / Revision 9: PARTIAL hoặc BLOCKED
```

Phân loại failure:

```text
production bug -> sửa code và tạo SHA mới;
environment/DB failure -> BLOCKED;
ignored test ngoài scope -> ghi ignored, không sửa tùy tiện.
```

## 8. Validation nếu có code sửa

Nếu R9 chỉ chạy remote và không sửa production code, R8 local evidence vẫn hợp lệ cho SHA đã audit.

Nếu code thay đổi, phải chạy lại:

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

## 9. Deliverable

Sau remote CI hoặc xác định blocker, tạo:

```text
docs/skills/phase-2/revision-9-rp.md
```

Report cần ghi:

```text
exact SHA
files/code scope audited
local evidence
remote workflow/run/job
MariaDB/migration result
skill test result
ignored/blocked/deferred classification
local/remote/release acceptance
known limitations
final PASS/PARTIAL/BLOCKED
```

Không sửa report R8; R8 giữ historical local verification.
