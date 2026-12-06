# ForgeRust Skills Repair — Revision 5
## Kế hoạch bắt buộc skill preflight trước khi agent làm việc

> Ngày: 2026-12-06
>
> Phạm vi: MCP CLI stdio runtime và agent workflow hiện tại.
>
> HTTP/Streamable HTTP: ngoài phạm vi vì chưa tích hợp vào ForgeRust application server.

## 1. Lý do mở Revision 5

Revision 1–4 đã xác minh:

```text
skills_discover: hoạt động
skills_load: hoạt động
skills_discover_and_load: hoạt động
search global-first: PASS bounded
MCP CLI stdio discovery/load: PASS bounded
```

Nhưng hiện tại agent mới chỉ được **hướng dẫn** gọi skill qua tool description. Đây chưa phải enforcement bắt buộc.

Rủi ro còn lại:

```text
agent có thể bắt đầu coding/review/refactoring;
không gọi skills_discover hoặc skills_discover_and_load;
không có SkillUsageEvidence;
MCP server vẫn không từ chối workflow thiếu skill preflight.
```

Trạng thái:

```text
Skill preflight instruction: PASS
Skill preflight enforcement: NOT IMPLEMENTED
Revision 5: OPEN — code change required
```

## 2. Mục tiêu

Trước khi agent thực hiện coding/review/refactoring trong workflow ForgeRust, phải có skill preflight thành công:

```text
new agent task/session
  -> skills_discover_and_load
  -> content được load và verify
  -> SkillUsageEvidence được lưu trong session
  -> agent được phép tiếp tục workflow
```

Nếu chưa có evidence hợp lệ, workflow phải trả lỗi bounded:

```text
skill_preflight_required
```

Không được coi tool description là enforcement duy nhất.

## 3. Phạm vi enforcement

Gate áp dụng cho các workflow:

```text
coding
review
refactoring
```

Gate không chặn các thao tác bootstrap hoặc chính preflight:

```text
initialize
ping
tools/list
skills_discover
skills_load
skills_discover_and_load
health/status diagnostics
```

Không được cho request tự truyền project khác để bypass gate. Project context vẫn lấy từ MCP session binding.

## 4. Evidence bắt buộc

Một preflight thành công phải tạo evidence tối thiểu:

```text
skill_id
scope
project_id
content_checksum
source_revision
query/task context
loaded_at hoặc session sequence
```

Evidence phải chứng minh content đã được load thành công, không chỉ chứng minh discovery trả metadata.

Điều kiện evidence hợp lệ:

```text
skill_id thuộc result set của session;
content_checksum khớp snapshot đã load;
expected_revision khớp;
scope khớp project binding;
content không rỗng;
skill còn active;
project skill chỉ thuộc current project;
evidence nằm trong session hiện tại hoặc task context hợp lệ.
```

## 5. Thiết kế runtime đề xuất

### Session preflight state

MCP session cần giữ trạng thái riêng:

```text
preflight_required: bool
preflight_evidence: Vec<SkillUsageEvidence>
workflow_started: bool
```

Hoặc một state machine tương đương:

```text
Created
  -> PreflightPending
  -> PreflightSatisfied
  -> WorkAllowed
```

Không dùng boolean do agent truyền vào để đánh dấu preflight hoàn tất.

### Admission gate

Trước khi admit workflow có capability coding/review/refactoring:

```text
if no valid preflight evidence:
    reject skill_preflight_required
else:
    allow workflow
```

Gate phải nằm ở production workflow/tool admission boundary, không chỉ ở test helper hoặc prompt text.

Nếu repository hiện chưa có coding/review/refactoring MCP tools, phải:

```text
định nghĩa shared preflight guard/service trước;
tích hợp vào các workflow/tool admission hiện có;
không tạo fake coding tool chỉ để claim enforcement PASS.
```

## 6. Agent behavior contract

Tool description và agent instructions vẫn phải yêu cầu:

```text
At the start of every coding, review, or refactoring task, call skills_discover_and_load.
Read the returned skill content and applicable references before editing.
Do not access skill files directly.
```

Nhưng instruction chỉ là UX guidance. Runtime guard mới là authority.

Agent phải:

```text
1. Nhận task và current project context.
2. Gọi skills_discover_and_load.
3. Đọc content và references trả về.
4. Giữ evidence của session.
5. Chỉ sau đó gọi workflow coding/review/refactoring.
```

## 7. Security và isolation invariants

Không được bypass preflight bằng:

```text
request project_id khác;
truyền skill_id không thuộc discovery result;
truyền checksum giả;
truyền expected_revision giả;
gọi tool load trực tiếp rồi bỏ qua evidence;
tự ghi SkillUsageEvidence từ agent input;
đọc file skill trực tiếp ngoài server loader.
```

Server vẫn phải giữ:

```text
global-first discovery;
project isolation;
checksum/revision verification;
content/reference size bounds;
unknown scope rejection;
EOF/no-orphan.
```

Skill content không cấp authorization. Preflight chỉ xác nhận policy/instruction đã được đọc; nó không cấp quyền filesystem, database, shell, network hoặc project khác.

## 8. Test bắt buộc

### Unit/domain tests

Bổ sung test cho:

```text
preflight state bắt đầu là pending;
discovery_and_load thành công chuyển state sang satisfied;
content rỗng không satisfy;
checksum mismatch không satisfy;
revision mismatch không satisfy;
wrong project scope không satisfy;
expired/invalid evidence bị reject;
workflow không nằm trong coding/review/refactoring không bị chặn.
```

### MCP CLI stdio tests

Dùng binary thật:

```text
initialize
-> tools/list
-> gọi coding/review/refactoring workflow khi chưa preflight
-> assert skill_preflight_required
-> skills_discover_and_load
-> gọi workflow lại
-> assert admitted
```

Nếu hiện chưa có workflow tool tương ứng, test shared admission guard và ghi:

```text
runtime workflow integration: NOT VERIFIED — no production coding/review/refactoring tool
```

Không tạo fake tool để biến mục này thành PASS.

### Session lifecycle

Kiểm tra:

```text
preflight của session A không được dùng cho session B;
project A evidence không được dùng cho project B;
restart session phải yêu cầu preflight lại;
registry refresh không làm mất hoặc tự tạo evidence sai;
EOF kết thúc session và xóa state in-memory.
```

## 9. Live MCP client policy

Không cần restart MCP client sau mỗi lần gọi tool trong cùng session.

Trong một session:

```text
skills_discover_and_load
  -> evidence được lưu
  -> coding/review/refactoring workflow được admit
```

Chỉ cần reconnect/restart khi kiểm tra:

```text
session reset;
project binding mới;
EOF/no-orphan;
evidence isolation giữa các session.
```

Live vendor client smoke chỉ claim khi chạy client thật. Nếu không có giao diện live session:

```text
live preflight enforcement: NOT AVAILABLE
```

## 10. Acceptance criteria

Revision 5 chỉ PASS khi:

```text
agent instructions yêu cầu preflight;
runtime guard thực sự reject workflow trước preflight;
skills_discover_and_load tạo evidence hợp lệ;
workflow sau preflight được admit;
wrong checksum/revision/scope bị reject;
evidence không cross-session/cross-project;
real MCP CLI stdio test chứng minh behavior;
EOF/no-orphan không regression.
```

Nếu chưa có production coding/review/refactoring MCP workflow để gọi:

```text
Preflight service/guard: PASS nếu unit/domain evidence đầy đủ
End-to-end workflow enforcement: NOT VERIFIED
Overall Revision 5: PARTIAL
```

Không được ghi PASS toàn bộ chỉ từ tool description hoặc test private function.

## 11. Report update

Sau khi agent hoàn tất code/test, cập nhật trực tiếp:

```text
docs/skills/repair-phase/report.md
```

Thêm section:

```text
## Revision 5 — mandatory skill preflight

Code paths changed:
Preflight guard:
Evidence model:
Admission boundary:

Fresh tests:
  command: result/counts

Before preflight:
  coding workflow: rejected/admitted
  review workflow: rejected/admitted
  refactoring workflow: rejected/admitted

After preflight:
  coding workflow: rejected/admitted
  review workflow: rejected/admitted
  refactoring workflow: rejected/admitted

Session isolation:
EOF/no-orphan:
Live vendor session:
Blockers:
Final status:
```

Tách rõ:

```text
instruction evidence;
unit/domain guard evidence;
real MCP stdio evidence;
live client evidence;
unsupported/not-available evidence.
```

## 12. Không được làm

```text
không coi prompt/tool description là security gate;
không cho agent tự đánh dấu preflight;
không tạo fake coding tool;
không bypass project binding;
không bỏ checksum/revision guard;
không thêm arbitrary filesystem/shell/network capability;
không claim Claude/Codex compatibility khi chưa smoke thật;
không claim HTTP/Streamable HTTP integration.
```

## 13. Kết luận mở Revision 5

```text
Revision 5: OPEN
Primary issue: skill preflight chưa được runtime enforce
Instruction contract: đã có
Runtime admission guard: cần triển khai
MCP CLI stdio: IN SCOPE
HTTP/Streamable HTTP: OUT OF SCOPE
Overall acceptance: BLOCKED/PARTIAL cho đến khi có enforcement evidence
```
