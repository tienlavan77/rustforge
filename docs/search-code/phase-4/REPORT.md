# Phase 4 — Báo cáo tổng hợp Revision 1–39

> Ngày tổng hợp: 2026-12-03
>
> Mục đích: thay cho việc phải đọc toàn bộ các report/revision rời từ R1 đến R39. Tài liệu này giữ lại decision, evidence, acceptance boundary, trạng thái từng workstream và kế hoạch tiếp theo. Các file revision cũ có thể được xóa sau khi xác nhận report này đủ làm hồ sơ tham chiếu.

## 1. Phase 4 gồm năm phần

Phase 4 không phải một capability duy nhất. Kế hoạch gốc trong `README.md` chia thành năm workstream:

```text
Phần 1 — Live graph revision E2E
Phần 2 — Tests relation semantics
Phần 3 — Scale baseline và query-plan evidence
Phần 4 — Cursor pagination và cache
Phần 5 — Semantic extensions: embedding, LLM query expansion, cross-language
```

Trạng thái sau R39:

```text
Phần 1: PASS theo verified in-process/domain scope
Phần 2: PASS theo verified in-process/domain scope
Phần 3: CHƯA code/CHƯA nghiệm thu
Phần 4: CHƯA code/CHƯA nghiệm thu
Phần 5: TẠM GÁC — không triển khai
```

Không được diễn giải `Verified in-process/domain release scope: PASS` thành `toàn bộ Phase 4 PASS`.

Trạng thái tổng thể chính xác:

```text
Phase 4 verified scope: PASS cho Phần 1–2
Phase 4 broader overall: PARTIAL
Phase 4 complete: CHƯA
```

## 2. Nguyên tắc bất biến xuyên suốt R1–R39

Mọi implementation và acceptance của ForgeRust search-code phải giữ:

```text
project_id ở mọi database read/write/query/update/delete/relation mutation
FileService là filesystem boundary và giữ root confinement
parser candidate là evidence, không tự động là resolved relation
không resolve từ basename, symbol name, path similarity hoặc first candidate
stale/ambiguous/unresolved/unsupported/deleted không được trả current/resolved
checksum/index_version/graph_version/publication guards không bị bỏ
watcher enqueue không đồng nghĩa indexing thành công
file row không đồng nghĩa graph publication
worker chỉ complete sau khi indexing transaction commit
retry/re-index không tạo duplicate logical relation
CLI và HTTP dùng chung SearchRequest -> code_search::search -> SearchResponse
search không mutate index
query/limit/related limit/timeout/concurrency phải bounded
ignored test không được tính capability PASS
local validation không thay thế remote CI evidence
```

MCP nằm ngoài release chain này và không được trộn vào Phase 4.

## 3. Baseline trước Phase 4

Phase 4 được mở sau khi Phase 3 bounded product release đã PASS theo verified scope:

```text
Phase 1 deterministic human-language search: PASS
Phase 2 evidence-backed imports/calls/references/dependencies: PASS
candidate/publication/version/stale policy: PASS
project/candidate isolation: PASS
Phase 3 authenticated HTTP Search MVP: PASS
CLI/HTTP domain parity: PASS
bounded query/limit/relation validation: PASS
structured observability không log secret: PASS
local validation và remote GitHub Actions runtime: PASS
```

Phase 3 release evidence được ghi nhận qua remote GitHub Actions trên branch:

```text
ci/phase3-search-validation
```

## 4. Chronology R1–R10 — khởi động và chốt contract

### R1–R4 — baseline, live graph và schema audit

Các revision đầu tiên:

- freeze Phase 3 contract trước khi mở Phase 4;
- xác định source of truth là ForgeRust Code Index/Code Graph thật;
- lập E2E chain watcher → durable job → worker → reconciliation → publication → search;
- xác định watcher enqueue không đủ để claim graph publication;
- audit live graph publication và tests-relation schema;
- giữ các capability chưa đủ evidence ở `DEFERRED`, không ép PASS.

Các boundary đã được chốt:

```text
watcher event != source indexed successfully
source indexed successfully != graph published successfully
```

### R5–R7 — scope lock và deferred policy

Các revision tiếp tục khóa:

- không thêm LLM/embedding vào search core;
- không thêm FULLTEXT, cursor hoặc cache chỉ vì dự đoán;
- không suy luận relation từ tên/path;
- rename graph publication, tests relation semantics, scale, cursor/cache và semantic extension chỉ mở khi có requirement/evidence;
- MCP không thuộc Phase 4 mặc định.

Kết luận của giai đoạn này:

```text
Workstream A live graph: chỉ PASS khi publication N -> N+1 được assert
Tests relation: DEFERRED nếu direction/publication/version semantics chưa đủ
Scale/FULLTEXT: DEFERRED nếu chưa có SLO/query-plan evidence
Cursor/cache: DEFERRED nếu chưa có requirement/degradation evidence
Semantic extension: chưa triển khai
```

### R8–R10 — live graph modify/delete và release boundary

Các revision này tập trung bảo vệ và nghiệm thu live graph mutation:

```text
create/modify/delete source
-> watcher
-> durable job
-> worker
-> index/reconciliation
-> graph publication
-> API/CLI current revision
-> stale revision bị loại
```

R10 chốt:

```text
Phase 4 Workstream A modify/delete: PASS theo verified scope
rename graph publication: DEFERRED
 tests relation semantics: DEFERRED tại thời điểm đó
scale/FULLTEXT: DEFERRED
cursor/cache: DEFERRED
MCP: OUT OF SCOPE
```

## 5. Chronology R11–R14 — mở tests relation theo evidence

### R11 — bảo toàn Workstream A

R11 xác nhận live graph modify/delete vẫn PASS trong verified scope và yêu cầu không làm regression bounded search/API. Tests relation vẫn phải có schema/row direction/publication evidence trước khi code.

### R12 — tests relation semantics

R12 mở tests relation với contract phải xác minh từ migration/model/repository/database:

```text
code_index_tests.test_file_id -> source_file_id
project_id scope
checksum/index/publication evidence
RelatedResult mapping
stale/delete behavior
```

Search tests chứng minh current relation direction/scope và guards. Không được dùng fixture để suy ra capability production worker nếu production path chưa chạy.

### R13 — stale/delete hardening

R13 bổ sung/kiểm tra:

- stale test checksum rejection;
- stale source checksum rejection;
- endpoint deletion filtering;
- current publication/version guards;
- candidate evidence không bị trả như resolved/current.

### R14 — live tests-relation mutation harness

R14 thiết kế production-path acceptance cho modify/delete:

```text
modify test
modify source
delete test
delete source
```

R14 giữ distinction giữa direct DB fixture và live worker acceptance. Không bỏ `#[ignore]` khi subprocess lifecycle chưa chứng minh được.

## 6. Chronology R15–R18 — target evidence và deferred resolution

### R15 — parser target hint

Parser phải lấy evidence explicit từ source contract, ví dụ:

```rust
#[forgerust_test = "src/auth.rs"]
#[test]
fn register_test() {}
```

Parser candidate phải lưu:

```text
name
target_hint
line
```

Không match target bằng basename, symbol name, conceptual meaning hoặc first candidate.

### R16 — deferred source resolution

R16 thiết kế:

- persist `target_path_hint`;
- nullable `source_file_id`;
- pending relation index;
- deferred resolution khi source được index sau test;
- logical relation identity để retry/idempotency không duplicate;
- project-scoped resolution.

Các case bắt buộc:

```text
test job trước source job
source job trước test job
idempotent retry
modify
 delete
```

### R17 — logical identity và pending relation

R17 hoàn thiện schema/runtime cho logical identity:

```text
(project_id, test_file_id, test_name, target_path_hint)
```

Mọi relation mutation phải bind project scope. Pending relation không được trả current/resolved trước khi authoritative source evidence tồn tại.

### R18 — worker-stage diagnostics

R18 truy dấu từng stage:

```text
watcher
job enqueue
claim/lease
read via FileService
parse
replace_file
relation resolution
reconciliation
publication
search visibility
```

Kết luận quan trọng: log enqueue hoặc `process_once == true` không phải bằng chứng terminal completion, relation creation hoặc graph publication.

## 7. Chronology R19–R26 — production boundary và worker integration

### R19–R20 — nghiệm thu worker path còn thiếu

Các revision này tập trung thu hẹp blocker từ live subprocess harness và phân biệt:

```text
fixture evidence
in-process worker evidence
subprocess evidence
publication/search evidence
```

Không chuyển status sang PASS khi chỉ có fixture hoặc polling không quan sát được authoritative row.

### R21 — production indexing boundary

R21 xác minh production boundary:

```text
parse_scanned_file
-> index_repository::replace_file
```

Các case source-before-test và test-before-source đều được xử lý; idempotent relation identity được kiểm tra. Một lỗi parameter-binding trong resolved INSERT đã được sửa đúng thứ tự.

### R22–R23 — deferred resolution và subprocess boundary

R22/R23 tiếp tục xác minh deferred source resolution, pending target evidence và live worker wiring. Kết luận chính xác:

```text
production indexing boundary: PASS
subprocess worker relation creation: BLOCKED
```

Không suy ra subprocess PASS từ in-process evidence.

### R24 — production worker entrypoint

R24 nối production worker vào indexing/reconciliation path:

```text
index_worker::process_once
-> replace_file/remove_file
-> reconciliation
```

Worker phải complete job sau production transaction commit và fail/retry khi indexing lỗi.

### R25 — worker acceptance

R25 xác minh thêm worker entrypoint, source/test ordering và publication prerequisites. Direct SQL relation insertion không được dùng cho live acceptance.

### R26 — mutation fixture guidance

R26 xác định mutation fixture phải đi qua production parser/index/worker path; các mutation còn thiếu phải giữ `DEFERRED` cho đến khi có evidence thật.

## 8. Chronology R27–R31 — mutation matrix, parity và release hardening

### R27–R28 — modify-test và baseline worker relation

R27/R28 mở rộng từ initial relation sang modify-test:

```text
initial relation
modify test giữ explicit target hint
modify test bỏ target hint
```

Modify source, delete và subprocess lúc đầu còn deferred; in-process worker path được ưu tiên thay vì dựa vào unreliable subprocess stderr/tracing.

### R29 — full in-process mutation matrix

R29 nghiệm thu ma trận in-process:

```text
initial
modify test keeping hint
modify test removing hint
modify source
delete test
delete source
idempotency
project isolation
publication/search
```

Evidence report ghi:

```text
worker_watcher: 8 passed, 1 ignored
```

Ignored subprocess relation không tính capability PASS.

### R30 — CLI/HTTP parity và retry decision

R30 nghiệm thu:

- CLI/HTTP `relation=tests` semantic parity;
- lock-contention retry;
- status distinction của `process_once` và terminal job status;
- failure-injection rollback còn `PARTIAL/BLOCKED` vì chưa có accepted fault-injection seam;
- subprocess relation còn `BLOCKED / OUT OF CURRENT RELEASE SCOPE`.

### R31 — release hardening

R31 nghiệm thu:

- error propagation: failed indexing không biến thành completed job giả;
- deterministic serial validation;
- giữ ignored tests và scope boundaries;
- chưa claim remote evidence mới cho đến khi có exact SHA/run.

## 9. Chronology R32–R35 — remote CI và release freeze

### R32 — exact SHA remote evidence

R32 ghi nhận release evidence:

```text
release commit: eef15b0306649cb881e4df3678283fb43e03af1d
remote run: 47016849573
remote job: 143948336789
exact SHA: PASS
remote workflow: success
MariaDB readiness: success
validation gate: success
```

### R33 — closure report

R33 ghi nhận baseline closure sau remote validation:

```text
branch: ci/phase3-search-validation
release commit: 9e87fb5dae6e2e6f93eeb7965442ebc2925bba59
remote run: 47017253168
remote job: 143949717719
headSha match: PASS
workflow conclusion: success
MariaDB readiness: success
validation gate: success
```

Baseline:

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

Release wording chính xác:

```text
Verified in-process/domain release scope: PASS
Phase 4 broader overall: PARTIAL
```

### R34 — release freeze/handoff

R34 không sửa production/test/migration/MCP. R34 khóa:

```text
failure-injection rollback: PARTIAL/BLOCKED
subprocess watcher relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
rename graph publication: DEFERRED
MCP: OUT OF SCOPE
```

### R35 — final closure/no-code change

R35 xác nhận không mở implementation loop mới khi chưa có trigger. Verified scope vẫn PASS, broader Phase 4 vẫn PARTIAL.

## 10. Chronology R36–R39 — skill và continuation guidance

### R36 — ForgeRust coder skill

R36 ghi nhận skill ForgeRust coder và references:

```text
.agents/skills/forgerust-coder/
.agents/skills/forgerust-coder/references/forgerust-invariants.md
.agents/skills/forgerust-coder/references/review-rubric.md
```

Không có production Rust change. Validator chuyên biệt chưa chạy được vì môi trường thiếu Python module `yaml`; frontmatter/references được kiểm tra thủ công.

### R37 — review tài liệu/audit theo skill

R37 ban đầu review cấu trúc skill; sau đó được cập nhật để ghi nhận security audit Codex tại:

```text
docs/audits/security.md
```

Kết luận:

```text
security audit document quality: PASS
rust-review alignment: PASS
ForgeRust boundary alignment: PASS
production remediation: NONE
security findings independently reproduced: NOT CLAIMED
```

Security audit không phải search-code remediation và không thay đổi Phase 4 search contract.

### R38 — hoàn tất skill installation

R38 nghiệm thu layout ba skill:

```text
forgerust-coder
rust-best-practices
rust-review
```

Đã loại khỏi cài đặt:

```text
MCP
Bevy-specific guidance
rust-port
```

Clone BeautifulRust tạm tại `.forgerust/tmp/BeautifulRust` được thêm vào `.gitignore`. R38 là skill/documentation-only, không claim Rust validation mới.

### R39 — search-code continuation guidance

R39 thêm continuation reference và hướng dẫn gate cho:

```text
subprocess watcher relation
failure-injection rollback
rename graph publication
search scalability
search correctness regression
```

R39 chỉ là guidance, không có production code hoặc capability mới. R39 không phải closure của toàn bộ năm phần Phase 4.

## 11. Acceptance matrix cuối R1–R39

| Capability | Trạng thái | Evidence/ghi chú |
|---|---|---|
| Deterministic human-language search | PASS | Phase 1/3 baseline |
| Project isolation | PASS | Search/index/relation guards và tests |
| Evidence-backed imports/calls/references/dependencies | PASS | Phase 2 contract |
| Live graph in-process mutation lifecycle | PASS | R29 full in-process matrix |
| Initial tests relation | PASS | Production parser/index/worker path |
| Modify test giữ/bỏ explicit hint | PASS | In-process mutation matrix |
| Modify source | PASS | In-process mutation matrix |
| Delete test/source | PASS | In-process mutation matrix |
| Idempotent retry/re-index | PASS happy path | Failure-injection atomicity chưa PASS |
| Current/stale/delete guards | PASS | Checksum/publication/version guards |
| CLI/HTTP parity | PASS | R30 relation parity |
| Auth/project scope | PASS | API tests |
| Lock-contention retry | PASS | R30 |
| Error propagation | PASS | R31 |
| Remote exact SHA CI | PASS | R32/R33 baseline |
| Subprocess watcher relation | BLOCKED / OUT OF CURRENT RELEASE SCOPE | Ignored test, chưa đủ chain evidence |
| Failure-injection rollback | PARTIAL/BLOCKED | Chưa có accepted fault-injection seam |
| Rename graph publication | DEFERRED | Chưa có atomic rename contract |
| Scale/query-plan baseline | NOT IMPLEMENTED | Phần 3 của Phase 4 |
| FULLTEXT/projection optimization | DEFERRED | Chưa có bottleneck evidence |
| Cursor pagination | NOT IMPLEMENTED | Phần 4 của Phase 4 |
| Cache | NOT IMPLEMENTED | Phần 4 của Phase 4 |
| Embedding | DEFERRED / NOT IMPLEMENTED | Phần 5 tạm gác |
| LLM query expansion | DEFERRED / NOT IMPLEMENTED | Phần 5 tạm gác |
| Cross-language semantic support | DEFERRED / NOT IMPLEMENTED | Phần 5 tạm gác |
| MCP | OUT OF SCOPE | Plan riêng |

## 12. Release evidence

### Local baseline

```text
worker_watcher: 8 passed, 1 ignored
search_code: 16 passed
search_api: 5 passed
all-targets serial: PASS
phase3 validation: PASS
```

### Remote baseline

```text
branch: ci/phase3-search-validation
release commit: 9e87fb5dae6e2e6f93eeb7965442ebc2925bba59
remote run: 47017253168
remote job: 143949717719
headSha match: PASS
workflow conclusion: success
MariaDB readiness: success
validation gate: success
```

Ignored tests:

```text
subprocess relation: BLOCKED / OUT OF CURRENT RELEASE SCOPE
isolated migration test: requires isolated database fixture
```

Không tính ignored test vào capability PASS.

## 13. Kế hoạch tiếp theo — chỉ Phần 3 và Phần 4

### Phần 3 — Scale baseline/query-plan

Kế hoạch code đã ghi tại:

```text
docs/search-code/phase-4/revision-40.md
```

Thứ tự:

```text
1. mở rộng benchmark fixture cấu hình được;
2. đo exact/Vietnamese/path/language/kind/related/ambiguous cases;
3. tách cold/warm/concurrent bounded modes;
4. tính p50/p95/p99, errors/timeouts, result/related counts;
5. thu thập MariaDB EXPLAIN/query-plan evidence;
6. chỉ đề xuất FULLTEXT/projection khi có bottleneck thật;
7. ghi revision-40-3-rp.md.
```

### Phần 4 — Cursor pagination/cache

Chỉ code sau khi Phần 3 hoặc product requirement mở gate:

```text
cursor: bind project/query/filter/sort/auth/revision
cache: bind project/request/auth/index/graph/resolver revision
```

Acceptance bắt buộc:

```text
stable ordering
no duplicate/missing pages
invalid/tampered cursor rejection
project/filter/query binding
cache isolation
revision invalidation
stale/delete safety
CLI/HTTP parity
bounded size/TTL/concurrency
```

Nếu top-N bounded contract vẫn đáp ứng và không có requirement:

```text
cursor: DEFERRED
cache: DEFERRED
```

### Phần 5 — tạm gác

Không code trong giai đoạn này:

```text
embedding
LLM query expansion
cross-language semantic resolution
MCP semantic adapter
```

## 14. Điều kiện release tiếp theo

Không claim Phase 4 full PASS cho đến khi từng capability được mở có evidence tương ứng. Với Phần 3–4:

```text
benchmark output không tự là PASS
cursor/cache phải có production shared-domain implementation
CLI/HTTP parity phải được test
remote CI phải khớp exact commit SHA khi có production code
```

Mọi report tiếp theo phải tách:

```text
implemented
verified
partial
deferred
blocked
not opened
```

## 15. Kết luận tổng hợp

```text
R1–R10: freeze contract, live graph E2E và scope/deferred policy
R11–R14: mở tests relation theo schema/evidence
R15–R18: explicit target evidence, pending/deferred resolution, worker diagnostics
R19–R26: production indexing/worker boundary và subprocess limitation
R27–R31: full in-process mutation matrix, parity, retry và error hardening
R32–R35: exact SHA remote CI, release freeze và closure
R36–R38: ForgeRust skills được cài và review
R39: continuation guidance cho search-code
```

Decision hiện tại:

```text
Phase 4 Phần 1: PASS
Phase 4 Phần 2: PASS theo verified in-process/domain scope
Phase 4 Phần 3: CHƯA CODE
Phase 4 Phần 4: CHƯA CODE
Phase 4 Phần 5: TẠM GÁC
Phase 4 broader overall: PARTIAL
```

Bản tổng hợp này là source-of-truth cho việc dọn các revision rời R1–R39. Không xóa `README.md`, `REPORT.md` này, các plan còn dùng cho Phần 3–4, hoặc report chứa evidence release nếu cần audit/traceability về sau.
