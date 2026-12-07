# Báo cáo rà soát đăng ký MCP `code_search`

Đối chiếu [repair-register.md](repair-register.md) với working tree hiện tại.
**Trạng thái R3: COMPLETE cho acceptance local trên `Fixture::isolated()`; full all-targets/remote CI chưa được claim.**

## Lỗi ban đầu và bằng chứng

Tài liệu ghi nhận `cargo run -- mcp tools register-builtin --builtin code_search --yes`
thoát mã 1 với `registry_unavailable`. Đây là lệnh CLI local, không cần token
admin HTTP. Lỗi công khai này chưa phân biệt được lookup actor, khóa registry
head, ghi manifest/capability, ghi revision/receipt, append audit hay commit.
Chưa chạy lại lệnh trên database dùng chung; nguyên nhân của lần lỗi ban đầu
chưa xác minh. Trạng thái đăng ký trên DB hiện tại chưa được kiểm tra.

`audit::append` hiện đọc cột nullable `event_digest` bằng nested `Option`
`String`, rồi dùng `Option` ngoài để biểu diễn có hay không có row. Một row
legacy với digest `NULL` có thể làm decode thất bại. Đây là giả thuyết cần
reproduce trong schema tạm; chỉ đổi kiểu đọc chưa đủ vì verifier hiện từ chối
audit trộn row legacy và row có digest. Cần xác minh append và restart theo
cùng contract integrity, giữ nguyên audit lịch sử.

## Đối chiếu implementation

| Mục | Kết quả rà soát | Việc còn lại |
|---|---|---|
| Handler và search domain | Có mapping compiled `code_search`; handler lấy project từ session và gọi shared `code_search::search`. | Xác minh qua binary stdio thật, gồm kết quả có symbol, project A/B/global, từ chối `project_id` trong arguments và `limit=51`. |
| Actor và lỗi CLI | Local registration đã yêu cầu active Admin actor; dispatcher đổi thành `MCP CLI command failed`; local errors đi qua `AppError`. | Chưa có subprocess test xác nhận stderr theo từng failure step. |
| Register và idempotency | Có nhánh tạo draft và đường trả về khi manifest đã tồn tại. Chưa có receipt/audit từ lần chạy lifecycle trên fixture. | Chứng minh register lặp lại không sinh revision/audit mới; xác minh rollback khi lỗi trước commit. |
| Giới hạn registry | `load()` đã đọc `LIMIT 6` và reject khi có hơn 5 row. | Chưa có test overflow riêng trên fixture. |
| Publish và enable | `code_search` đã có transition `published/disabled -> enabled`; local publish/enable/disable nhận revision và mutation ID từ CLI. | Chưa có lifecycle fixture chứng minh receipt/revision/idempotency cho code_search. |
| Policy và transport | `initialize` không seed `code_search`; register không tạo global policy cho `code_search`. Project policy vẫn được tạo khi expose. | Chưa có test `code_search` stdio thật sau register/publish/enable/expose. |

## Validation

```text
cargo check --all-targets
exit 0 — PASS

cargo test --test mcp_cli_tools_dynamic_registry --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored

cargo test --test mcp_cli_tools_agent_spawn --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored

cargo test --test mcp_stdio --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 3 passed, 0 failed, 0 ignored

cargo test --test mcp_cli_tools_local_mutation --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 2 passed, 0 failed, 0 ignored

cargo test --test mcp_reconciliation --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored

cargo test --test mcp_http_compat --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored

cargo test --test mcp_http --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored

cargo test --test mcp_cli_config --no-fail-fast -- --nocapture --test-threads=1
exit 0 — 1 passed, 0 failed, 0 ignored
```

Các test trên xác nhận mapping, project exposure isolation, stdio protocol,
local mutation boundary, restart reconciliation và HTTP parity. Chưa chạy
test lỗi CLI qua subprocess hoặc lifecycle đầy đủ trên
`Fixture::isolated()` trong lượt này. Chưa có receipt/revision, bằng chứng audit
sau restart, hay `structuredContent` và số kết quả từ một lần gọi
`tools/call code_search` thật. Không ghi vào DB dùng chung và không dùng kết quả
này để kết luận đã deploy, full all-targets PASS, remote CI hay production SLO.

## Thứ tự nghiệm thu tiếp theo

1. Dùng fixture MariaDB riêng với ba skill tools, preview draft và một ca audit
   legacy. Chạy binary thật để xác định bước lỗi trước khi sửa.
2. Chốt actor và sửa mapping lỗi; hoàn tất draft → publish → enable mà không
   cấp quyền mặc định. Kiểm tra receipt, idempotency, restart và audit.
3. Expose riêng project A, index fixture Rust qua parser/index/reconciliation
   rồi gọi stdio thật. Ghi query, limit, số kết quả và tóm tắt path, symbol,
   score, matched fields, index version; xác nhận cách ly và giới hạn request.

## R1 implementation update

Đã sửa:

```text
- bỏ code_search khỏi default initialize và global policy seed;
- cho phép lifecycle enable của compiled code_search sau publish/disable nhưng
  vẫn tách registry enabled khỏi project exposure;
- khôi phục active Admin actor cho local registration;
- đổi dispatcher message thành MCP CLI command failed;
- map local MCP lifecycle errors qua AppError;
- loader đọc thêm một row để phát hiện overflow;
- local mutation nhận revision và mutation_id từ CLI;
- đọc nullable audit digest bằng nested Option.
```

Đoạn trên là ghi nhận lịch sử R1. Các tiêu chí còn thiếu đã được nghiệm thu ở
phần R2 bên dưới; không dùng các số liệu lịch sử này thay cho evidence R2.

Validation bổ sung trong R1: `cargo fmt --check`, `cargo check --all-targets` và
`git diff --check` đều pass. Các test MCP/CLI/HTTP được liệt kê ở trên đều pass;
chúng chưa thay thế lifecycle subprocess đầy đủ trên Fixture::isolated.

## R2 implementation and acceptance report — 2026-12-07 (historical explicit-exposure contract)

R2 đã triển khai và nghiệm thu trên MariaDB schema disposable được tạo bởi
`Fixture::isolated()`; không đọc hoặc ghi database ứng dụng dùng chung.

### Thay đổi đã triển khai

- Sửa import test theo module production hiện tại: `files::checksum`,
  `code_index::index_repository`, `parser_registry` và `scope::CodeIndexScope`.
- Thêm test subprocess CLI thật cho toàn bộ lifecycle `register-builtin →
  publish → enable → project tools add` của `code_search`.
- Register lặp lại trả receipt idempotent, không tăng registry revision hoặc
  audit count; mutation ID khác payload trả `mutation_id_conflict`; revision cũ
  trả `registry_revision_conflict`.
- Bổ sung kiểm tra active Admin actor, registry head và audit integrity trước
  mutation. Lỗi local được phân loại bounded (`actor_missing`,
  `registry_head_missing`, `invalid_transition`) qua `AppError`; không log
  URL database, password, JWT, SQL hoặc payload thô.
- Giữ transaction atomic cho tool, capability, policy, revision, receipt và
  audit. Test transition bị từ chối chứng minh status và revision không đổi;
  rejected audit được giữ theo contract append-only.
- `code_search` không được seed global/wildcard policy; chỉ project được expose
  qua CLI. HTTP registry loại `code_search`, vì tool này chỉ được phép chạy qua
  stdio với project context đã bind. HTTP compatibility test xác nhận danh sách
  chỉ gồm ba skill tools.
- Registry loader phát hiện catalog overflow bằng cách đọc thêm row; audit
  verifier tiếp tục chấp nhận prefix legacy có digest nullable và từ chối chain
  bị tamper.

### Evidence lifecycle thật

```text
Fixture schema: forgerust_mcp_test_<uuid> (tự tạo và tự drop)
Admin actor: tạo trong fixture, role đọc từ MariaDB
revision: 1 → 2 (register draft) → 3 (publish) → 4 (enable)
project A/B: tạo riêng; chỉ A expose code_search trước, sau đó B expose riêng
index path: production ParserRegistry → replace_file → reconcile_project
stdio call: project A query=register, limit=10
result: 1 hit, src/auth_register.rs::register_account_alpha, score=30, index_version=1
isolation: A không thấy src/billing_beta.rs; B không thấy auth_register.rs
guards: project_id override, limit=51, query rỗng và relation arbitrary đều invalid
restart: persistent projection reload và audit integrity verify thành công
```

### Validation commands và kết quả

```text
cargo fmt --check                                      PASS
cargo check --all-targets                              PASS (chỉ có warning hiện hữu)
cargo test --test mcp_cli_tools_local_mutation ...     PASS — 8 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_dynamic_registry ...   PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_agent_spawn ...        PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_stdio ...                        PASS — 3 passed, 0 failed, 0 ignored
cargo test --test mcp_reconciliation ...               PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http_compat ...                  PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http ...                         PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_audit_retention ...              PASS — 2 passed, 0 failed, 0 ignored
cargo test --test mcp_persistence ...                  PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_operations ...                   PASS — 2 passed, 0 failed, 0 ignored
cargo test --test mcp_admin_tools ...                  PASS — 1 passed, 0 failed, 0 ignored
git diff --check                                      PASS
```

### Phạm vi còn để riêng

R2 local acceptance đã đạt theo contract explicit exposure tại thời điểm đó. Báo cáo không claim full `cargo test --all-targets`
ở lượt này, remote CI, production deployment hoặc SLO. HTTP `code_search` được
chủ động giữ ngoài transport HTTP; acceptance của nó là project-scoped stdio.

## R3 implementation and acceptance report — 2026-12-07 (historical mutation contract)

R3 xử lý lỗi quan sát được `MCP CLI command failed: mutation_id_conflict` mà
không nới lỏng idempotency guard. Local CLI giờ dùng đúng `--reason-code` trong
payload hash và audit; cùng UUID chỉ replay được khi toàn bộ tham số giống nhau.

### Thay đổi R3

- Thêm parser `Reason::parse` cho `maintenance`, `release`, `validation`; loại
  bỏ hard-code `Reason::Release` trong `local_mutate`.
- Giữ `mutation_id_conflict` cho UUID đã dùng với operation, revision, resource
  hoặc reason khác. CLI thêm hướng dẫn dùng UUID mới cho mỗi lifecycle step hoặc
  retry nguyên lệnh; `registry_revision_conflict` hướng dẫn lấy revision mới từ
  `mcp tools list`.
- `mcp tools list --json` trả `transport`, `revision` và danh sách tool; text
  mode in `registry revision=<n>` trước các row hiện có. Revision và rows được
  đọc trong cùng transaction snapshot.
- Giữ `--mutation-id` bắt buộc để tương thích admin HTTP và tránh auto-UUID làm
  mất khả năng replay có chủ đích; help của CLI mô tả rõ UUID mới/replay exact.
- Không đổi HTTP public error contract: HTTP vẫn trả mã bounded
  `mutation_id_conflict` cùng `request_id`, không trả hướng dẫn CLI hoặc payload.
- Bổ sung bilingual documentation cho các hàm production/test được chạm.

### Evidence R3

```text
Fixture: MariaDB schema disposable riêng cho từng test, tự drop sau test
CLI register: revision 1 → 2, mutation UUID riêng
CLI publish --reason-code maintenance: revision 2 → 3
Audit committed reason_code: maintenance
Exact publish replay: trả đúng receipt cũ, không tăng revision/audit committed
Đổi maintenance → release cùng UUID: mutation_id_conflict + hướng dẫn UUID mới
Dùng UUID của register cho publish: mutation_id_conflict, status/revision giữ nguyên
Stale revision: registry_revision_conflict + hướng dẫn chạy mcp tools list
CLI → HTTP publish replay: PASS
HTTP → CLI enable replay với validation: PASS
HTTP conflict: error=mutation_id_conflict, chỉ thêm request_id bounded
Approved CLI disable: PASS, revision cuối=6, audit reason=validation
Audit restart/integrity: PASS
```

### Validation R3

```text
cargo fmt --check                                      PASS
cargo check --all-targets                              PASS (chỉ warning hiện hữu)
cargo test --test mcp_cli_tools_local_mutation ...     PASS — 11 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_dynamic_registry ...   PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_agent_spawn ...        PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_stdio ...                        PASS — 3 passed, 0 failed, 0 ignored
cargo test --test mcp_reconciliation ...               PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http_compat ...                  PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http ...                         PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_audit_retention ...              PASS — 2 passed, 0 failed, 0 ignored
cargo test --test mcp_persistence ...                  PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_operations ...                  PASS — 2 passed, 0 failed, 0 ignored
cargo test --test mcp_admin_tools ...                 PASS — 1 passed, 0 failed, 0 ignored
git diff --check                                      PASS
```

Phần R3 trên là bằng chứng lịch sử cho mutation contract; kết luận
`code_search` phải expose thủ công đã được thay thế bởi yêu cầu default project
scoped ở phần cập nhật dưới đây.

## R3 updated implementation — default project-scoped `code_search`

Revision mới yêu cầu mọi project đã bind trên stdio dùng được `code_search` ngay,
không cần `mcp project tools add`. Thay đổi đã hoàn tất ở production path:

- `persistence::initialize()` seed `code_search@1` enabled trên registry mới và
  chỉ tạo policy `project / project_id=NULL / admin / CodeSearch / allow`; không
  tạo global policy.
- `stdio_visible_names()` dùng evaluator policy chung, nhận wildcard project,
  exact project và để deny active override allow. Phiên global vẫn không thấy
  CodeSearch; HTTP bootstrap/descriptor vẫn loại tool này.
- Registry cũ khi register `code_search` seed wildcard project policy trong cùng
  transaction. Khi enable một row legacy đã enabled nhưng thiếu policy, mutation
  vẫn ghi revision/receipt/audit bình thường rồi sửa policy; không tạo fake
  short-circuit receipt. Wildcard deny active được giữ nguyên và không bị allow
  tự động ghi đè.
- Giữ nguyên project binding, chặn `arguments.project_id`, shared search domain,
  A/B isolation, idempotency và HTTP error redaction.
- Test skill exposure đã xóa wildcard `SkillSearch` trong fixture, không làm yếu
  evaluator production.

### Evidence default và legacy repair

```text
fresh_registry_code_search_is_default_project_tool: PASS
  project A/B đều thấy và gọi code_search không cần project tools add;
  A chỉ nhận src/alpha.rs, B chỉ nhận src/beta.rs;
  global không thấy; project_id override trả project_context_mismatch.
enable_repairs_legacy_code_search_policy_without_overriding_deny: PASS
  registry cũ revision > 1 được repair; audit failure rollback; exact replay
  không ghi; deny exact và deny wildcard không bị ghi đè.
local_cli_code_search_lifecycle_and_stdio_execution: PASS
  legacy register → publish → enable; register seed đúng một wildcard policy;
  stdio A/B isolation và HTTP code_search không visible.
```

### Validation updated R3

```text
cargo fmt --check                                      PASS
cargo check --all-targets                              PASS (warning hiện hữu)
cargo test --test mcp_cli_tools_local_mutation ...     PASS — 13 passed, 0 failed, 0 ignored (gồm default + repair)
cargo test --test mcp_cli_tools_dynamic_registry ...   PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_cli_tools_agent_spawn ...        PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_stdio ...                        PASS — 3 passed, 0 failed, 0 ignored
cargo test --test mcp_reconciliation ...               PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http_compat ...                  PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_http ...                         PASS — 1 passed, 0 failed, 0 ignored
cargo test --test mcp_audit_retention ...              PASS — 2 passed, 0 failed, 0 ignored
git diff --check                                      PASS
```

Các suite trên dùng MariaDB schema disposable từ `Fixture::isolated()` và root
fixture qua `FileService`; không xóa database dùng chung. `cargo test
--all-targets`, remote CI, production deployment và SLO chưa được claim.
