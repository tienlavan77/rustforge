# ForgeRust Skills Phase 1 — Revision 2
## Hướng dẫn tiếp theo sau `revision-1-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: kiểm tra evidence Phase 1 và triển khai parser/folder scanner làm nền cho ingest.
>
> Nguồn: `docs/skills/phase-1/revision-1-rp.md`, `docs/skills/phase-1/revision-1.md`, `docs/skills/plan.md`.

## 1. Nghiệm thu Revision 1

R1 đã triển khai:

```text
migration skills + skill_references
nullable global/project scope
scope_key = COALESCE(project_id, 0)
project/reference cascade
SkillScope và lifecycle model
typed errors
repository insert/lookup/visible/upsert/reference lookup
metadata integration coverage
```

Trạng thái hiện tại:

```text
Skill catalog Phase 1: PASS local database scope
Remote CI: NOT RUN
```

Không mở rộng claim thành remote-verified. Dòng validation:

```text
skills_metadata integration: PASS when MariaDB migration is available
```

phải được hiểu là evidence có điều kiện theo môi trường database; Codex cần giữ distinction giữa test thực sự chạy, ignored/blocked và chưa chạy.

Không cần sửa R1 migration/model/repository chỉ để bắt đầu R2 nếu audit code xác nhận đúng các invariant sau:

```text
global project_id IS NULL;
project skill project_id = N;
project N không đọc project M;
global không bị cascade theo project;
project skill và references cascade đúng;
nullable global query dùng IS NULL;
unique scope behavior được MariaDB kiểm chứng.
```

## 2. Mục tiêu Revision 2

R2 chuyển sang Phase 2 của plan:

```text
parse SKILL.md
đọc frontmatter hiện tại và metadata mở rộng tùy chọn
parse headings
xác định references an toàn
scan folder skill
trả deterministic scan report
```

R2 chưa ghi database và chưa thêm CLI/API. Persistence vẫn giữ ở R1; ingest service sẽ là phase kế tiếp.

## 3. Files cần tạo hoặc cập nhật

Tạo:

```text
src/modules/skills/parser.rs
src/modules/skills/scanner.rs
tests/skill_parser.rs
tests/skill_scanner.rs
```

Cập nhật nếu cần:

```text
src/modules/skills/mod.rs
src/modules/skills/model.rs
src/modules/skills/error.rs
```

Không thêm SQL hoặc thay đổi migration trong R2 trừ khi audit tìm thấy lỗi R1 đã được chứng minh bằng test.

## 4. Parser contract

### 4.1 Input

Parser nhận bytes/nội dung của một `SKILL.md` và context path đã được scanner xác minh:

```text
skill directory
SKILL.md relative path
source scope global/project
```

Parser không tự mở arbitrary absolute path. Việc đọc file phải do approved filesystem boundary/scanner thực hiện.

### 4.2 Frontmatter backward compatibility

Bắt buộc parse format hiện có:

```yaml
---
name: forgerust-coder
description: ForgeRust coding conventions...
---
```

Metadata mở rộng optional:

```yaml
version: "1"
languages:
  - rust
tasks:
  - code
triggers:
  - project isolation
priority: 100
precedence: global
```

Yêu cầu:

```text
name bắt buộc và bounded;
description bắt buộc và bounded;
version optional, default ổn định nếu thiếu;
languages/tasks/triggers optional;
priority bounded;
precedence allowlist;
unknown field xử lý theo policy rõ ràng;
metadata conflict/duplicate key bị reject hoặc xử lý deterministic;
```

Không thêm YAML dependency chỉ vì schema hiện tại là key/value và list đơn giản. Nếu parser thủ công được dùng, phải reject cấu trúc vượt contract thay vì silently parse sai.

Không suy luận language/task từ tên thư mục hoặc nội dung khái niệm. Chỉ dùng metadata khai báo hoặc mapping policy đã được chấp thuận riêng.

### 4.3 Body và headings

Sau frontmatter, parser cần giữ:

```text
body markdown
headings theo thứ tự xuất hiện
heading level/title bounded
searchable sections nếu cần cho phase search
```

Không biến heading thành code symbol hoặc graph relation.

### 4.4 Output

Parser trả model trung gian, ví dụ:

```text
ParsedSkill
  metadata
  body
  headings
  references
  content_checksum
```

Checksum tính server-side từ bytes canonical được parser chấp nhận; không tin checksum do input cung cấp.

## 5. Reference contract

Reference hợp lệ phải:

```text
là path relative;
nằm dưới skill directory;
không bắt đầu bằng `/`;
không chứa `..` escape;
không follow symlink ra ngoài allowed root;
được giới hạn extension/size theo policy;
được checksum riêng;
```

R2 nên hỗ trợ reference được khai báo bằng convention hiện tại:

```text
<skill-dir>/references/*.md
```

Nếu parser đọc link Markdown trong body, chỉ thu nhận link relative hợp lệ và không coi mọi URL external là local reference. Không fetch network.

Reference output cần có:

```text
relative_path
title nếu có
content hoặc bounded excerpt theo contract
content_checksum
```

Không đọc `.git`, secret files hoặc file ngoài allowlist.

## 6. Folder scanner contract

Scanner nhận:

```text
canonical root
scope global hoặc project(N)
scan limits
 dry_run flag chỉ để report
```

Cấu trúc chuẩn:

```text
<root>/<skill-slug>/SKILL.md
<root>/<skill-slug>/references/*.md
```

Scanner phải:

```text
canonicalize root;
validate root policy;
quét bounded depth/file count/total bytes;
nhận diện SKILL.md deterministic;
validate skill slug/directory;
đọc qua approved filesystem boundary;
parse từng skill;
không follow symlink escape;
không scan .git hoặc excluded secret paths;
```

Không scan database hoặc mutate database trong R2.

### 6.1 Scan result

Trả result deterministic, sort theo relative path:

```text
added_candidate
updated_candidate
unchanged_candidate
invalid
skipped
```

Vì R2 chưa kết nối repository, `deleted` chưa được persist. Có thể trả danh sách source không còn tồn tại nếu scanner nhận baseline, nhưng không claim lifecycle database đã xử lý.

Mỗi invalid item cần:

```text
relative path
stage
typed error
redacted remediation
```

Một skill lỗi không được làm scanner panic hoặc làm mất kết quả skill hợp lệ khác.

### 6.2 Dry-run

`dry_run` ở R2 chỉ có nghĩa:

```text
scan + parse + report
không ghi database
không sửa filesystem
```

Scanner không được tự tạo `.agents`, sửa skill, sửa excludes hoặc cập nhật code index.

## 7. Security và boundary gates

Must fix:

```text
path traversal qua root/skill/reference;
symlink escape;
đọc file ngoài allowed root;
unbounded recursive scan;
đọc secret/.git ngoài allowlist;
network fetch external reference;
parser panic với malformed input;
checksum lấy từ client thay vì bytes thực;
scan project N làm thay đổi scope global/project M;
```

Giới hạn bắt buộc phải configurable hoặc constant rõ ràng:

```text
max depth
max skill files
max reference files
max file bytes
max total scan bytes
max metadata/string lengths
```

Error không log toàn bộ content skill nếu content có thể chứa dữ liệu nhạy cảm.

## 8. Tests bắt buộc

### Parser

```text
name/description frontmatter hiện tại parse được;
frontmatter thiếu name reject;
frontmatter thiếu description reject;
optional version/languages/tasks/triggers parse được;
invalid priority/precedence reject;
duplicate/invalid metadata xử lý deterministic;
headings parse đúng thứ tự;
malformed delimiter không panic;
content checksum ổn định;
size limit reject.
```

### References

```text
references/*.md parse được;
relative path hợp lệ;
absolute path reject;
../ traversal reject;
symlink ngoài root reject;
external URL không bị fetch;
reference checksum ổn định;
reference size/count limit hoạt động.
```

### Scanner

```text
nhiều skill directory scan đúng;
skill không có SKILL.md báo skipped/invalid theo policy;
invalid skill không chặn valid skill khác;
root ngoài policy reject;
.git/secrets bị bỏ qua;
bounded depth/file/bytes hoạt động;
relative result sort deterministic;
dry-run không mutate filesystem/database;
project/global scope chỉ nằm trong scan result, chưa persist.
```

Không dùng direct SQL để giả lập parser/scanner success. R2 là parser/scanner test; repository integration của R1 giữ nguyên.

## 9. Validation

Chạy:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --test skill_parser --no-fail-fast -- --test-threads=1
cargo test --test skill_scanner --no-fail-fast -- --test-threads=1
cargo test --test skills_metadata --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Nếu test database không có MariaDB:

```text
ghi BLOCKED/IGNORED chính xác;
không biến conditional PASS thành unconditional PASS;
parser/scanner unit tests vẫn phải chạy độc lập;
```

Report cần tách:

```text
parser tests
scanner tests
R1 metadata tests
passed
failed
ignored
blocked
pre-existing warnings
local validation
remote CI exact SHA hoặc NOT RUN
```

## 10. Acceptance R2

R2 chỉ PASS khi:

```text
SKILL.md hiện tại backward-compatible;
frontmatter validation deterministic;
headings/references parse đúng;
checksum server-side ổn định;
path/symlink/root boundaries pass;
scan bounded và không panic;
invalid skill không làm mất valid result;
dry-run không mutate;
R1 metadata regression không fail;
validation report trung thực.
```

Nếu parser/scanner đã code nhưng thiếu một nhóm boundary test:

```text
Skill Phase 1/2 R2: PARTIAL
```

Nếu chỉ có tài liệu:

```text
Skill Phase 1/2 R2: NOT IMPLEMENTED
```

Không claim database ingest, CLI/API hoặc skill search ở R2.

## 11. Handoff tiếp theo

Sau khi R2 hoàn tất, tạo:

```text
docs/skills/phase-1/revision-2-rp.md
```

Nếu report R2 PASS, phase kế tiếp là shared ingest service:

```text
SkillIngestRequest
SkillIngestSource = Folder | Cli | Api
SkillIngestResult
```

Nếu R1 database integration chưa được chạy trên exact environment, report R2 phải giữ rõ trạng thái R1 local/conditional và không gộp thành remote PASS.
