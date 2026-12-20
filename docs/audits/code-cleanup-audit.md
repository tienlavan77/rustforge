# Code Cleanup Audit and Roadmap

> Ngày audit: 2026-12-20
>
> Phạm vi: rà soát toàn bộ source Rust, CLI/TUI, chat lifecycle, agent/MCP, search/index/worker và các boundary persistence/security để xác định code thừa, stub, logic trùng lặp và cleanup an toàn.
>
> Trạng thái: **AUDIT ONLY** — chưa xóa hoặc refactor source code trong audit này. Các mục bên dưới là kết luận và đề xuất; mỗi thay đổi cần được thực hiện theo phase, compile/test và review riêng.

## 1. Phạm vi và bằng chứng

Audit dùng ForgeRust `code_search -> code_read` làm luồng chính để định vị symbol, đọc source theo checksum và kiểm tra caller/test/reference. Các kết luận về code không có caller là ứng viên cleanup, không phải bằng chứng duy nhất để xóa: Rust feature-gate, test-only path, compatibility adapter, runtime registration và side effect có thể không hiện như caller trực tiếp.

Phân loại trong tài liệu:

- **DELETE CANDIDATE**: ứng viên dead/no-op có bằng chứng reference thấp; chỉ xóa sau compile và test.
- **PRODUCT DECISION**: hành vi stub hoặc API công khai cần quyết định giữ, triển khai hay bỏ.
- **REFACTOR**: logic còn sống nhưng trùng lặp, query dư thừa hoặc có hiệu năng chưa tốt.
- **PRESERVE**: không được xóa chỉ vì caller search ít hoặc symbol trông thừa; đây là boundary an ninh, tương thích, persistence hoặc recovery.

## 2. Ứng viên dead/no-op có độ tin cậy cao

### 2.1 `status::execute` — DELETE CANDIDATE / PRODUCT DECISION

- Vị trí: `src/cli/commands/status.rs::execute`.
- Hiện trạng: hàm `pub async fn execute() {}` không thực hiện công việc.
- `src/cli/commands/mod.rs` vẫn export module `status`.
- Dispatcher xử lý `CliCommand::Status` bằng thông báo `Status command is not implemented yet.` và không gọi `status::execute`.

Đề xuất:

1. Nếu Status chưa nằm trong product scope: xóa module, export, variant và branch dispatcher đồng bộ.
2. Nếu cần Status: định nghĩa output/contract rồi triển khai qua production path, không giữ một no-op handler.
3. Không xóa riêng hàm mà để lại CLI variant hoặc help entry mồ côi.

### 2.2 `skills::parser::list_value` — DELETE CANDIDATE

- Vị trí: `src/modules/skills/parser.rs::list_value`.
- Hàm parse list theo separator nội bộ nhưng không có indexed caller.
- `parse_frontmatter()` không sử dụng helper này.
- Return type là `Result`, nhưng implementation hiện không có nhánh lỗi thực tế.

Đề xuất: exact-search caller trên toàn bộ target/feature, xóa helper nếu không có reference; chạy parser tests và `cargo check --all-targets` để bắt đường dẫn compile bị bỏ sót.

### 2.3 `agent::supervised` — DELETE CANDIDATE

- Vị trí: `src/cli/commands/agent.rs::supervised`.
- Có `#[allow(dead_code)]` và chỉ forward fixed defaults vào `supervised_config`.
- Không có indexed caller; logic đang được sử dụng nằm ở `supervised_config`.

Đề xuất: xác minh tất cả feature/target trước khi xóa wrapper và `allow(dead_code)`. Giữ `supervised_config` cùng các guard/cancel/budget behavior.

### 2.4 `tui::layout_transcript` — DELETE CANDIDATE

- Vị trí: `src/cli/commands/chat_session/tui.rs::layout_transcript`.
- Hàm chỉ wrap `history` thành rows.
- Không có indexed caller.
- Renderer hiện dùng `TranscriptViewport::visible_rows` và `wrap_transcript_line`.

Đề xuất: xóa helper nếu exact reference search và compile/test xác nhận không còn dùng. Không thay đổi transcript rendering trong cùng một patch cleanup; đây là cleanup dead helper, không phải thay đổi TUI layout.

## 3. Stub hoặc hành vi cần quyết định sản phẩm

### 3.1 CLI `Status`

Status hiện có command surface nhưng chưa có implementation. Cần quyết định một trong hai hướng:

- **Remove**: loại bỏ command, help text, enum/dispatcher branch và module.
- **Implement**: mô tả rõ status cần hiển thị (server, worker, database, session hay project), quyền truy cập, exit code và test contract.

Không nên để command tồn tại như capability giả.

### 3.2 `::retry`

Help của chat session quảng bá `::retry`, nhưng runtime hiện trả:

```text
Retry is not available without a persisted request.
```

Cần quyết định:

- tạm bỏ khỏi help/parser cho đến khi có persisted-request lifecycle hoàn chỉnh; hoặc
- triển khai retry thật, gồm request identity, idempotency, session lock, timeline/CAS, failure recovery và test không replay tool/effect đã chạy.

Không nên implement retry bằng cách gửi lại mù request cuối cùng.

## 4. Logic trùng lặp cần refactor, không phải xóa mù

### 4.1 Provider response buffering/parsing

`src/modules/agent_profiles/chat_transport.rs::ChatTransport::round` có logic tương tự `OpenAiChat::send`:

- đọc chunk response;
- giới hạn response khoảng 1 MiB;
- kiểm tra HTTP status;
- parse JSON;
- map lỗi transport/response.

Đề xuất:

1. Exact-search toàn bộ caller, feature và backend target của `round`.
2. Nếu dead thật: xóa sau compile/test.
3. Nếu còn live: trích xuất helper bounded JSON response dùng chung, giữ nguyên giới hạn 1 MiB và error mapping.

### 4.2 Search metadata snapshot

`src/modules/tools/code_search.rs` và `src/modules/code_index/search_repository.rs` hiện có flow dạng:

```text
fetch_rows()        -> đọc index_version/status
fetch_publication() -> đọc lại metadata cùng graph/resolver fields
```

Hai lần đọc có thể tạo snapshot không nhất quán trong lúc publication chuyển trạng thái: current/stale classification lấy từ metadata lần một nhưng graph/index metadata lấy từ lần hai.

Đề xuất refactor repository trả một combined metadata/publication snapshot trong một call, hoặc truyền cùng metadata đã đọc vào cả hai nhánh. Giữ nguyên `project_id` binding, checksum/version/publication guards và semantics stale/current.

### 4.3 Parser selection trong worker

`src/worker/index_worker.rs`, `src/modules/code_index/parser_registry.rs` và `src/modules/code_index/file_scanner.rs` hiện có khả năng chọn parser hai lần:

```text
registry.supports(path)
-> registry.parse(path)
   -> registry.supports(path) lần nữa
```

Đề xuất chọn một contract:

- `parse(path)` là điểm chọn duy nhất và worker map `UnsupportedLanguage` thành skip; hoặc
- thêm `parser_for(path)` trả parser đã chọn và tái sử dụng kết quả.

Không được làm mất trạng thái unsupported/skip hoặc biến lỗi parser thành job success.

## 5. Search/index performance cleanup

### 5.1 Related search N+1

`src/modules/tools/code_search.rs` và `src/modules/code_index/search_repository.rs` có pattern mỗi result lặp qua relation types, mỗi relation gọi query riêng, sau đó edge candidates lại có query bổ sung. Với limit mặc định 10, có thể phát sinh khoảng 40 relation queries trước candidate queries.

Đề xuất:

- batch relation/edge retrieval theo tập result IDs;
- bind `project_id` ở mọi query;
- apply deterministic global ordering và limit sau khi gom kết quả;
- giữ loại relation, direction, current/stale/unresolved semantics.

Đây là refactor hiệu năng; không được đổi output contract chỉ để giảm query.

### 5.2 Default relation list và `tests`

Explicit `relation="tests"` được hỗ trợ, nhưng default relation list hiện không bao gồm `tests`. Cần ghi rõ đây là contract có chủ ý bằng test/documentation, hoặc thay đổi default có migration/compatibility note. Không tự động thêm relation chỉ vì thấy enum/query hỗ trợ nó.

## 6. Code phải giữ nguyên

Không xóa các mục sau chỉ vì indexed caller ít, module có `allow(dead_code)`, hoặc code trông giống compatibility layer:

### Security và authorization

- `src/modules/auth/middleware.rs::authenticate_with_app_state` — authentication boundary.
- `src/modules/files/path_policy.rs::is_denied_path` — path confinement/security policy.
- credential validation and writing in `src/modules/files/cli_auth.rs::write_credential`.

### Filesystem, atomicity và server lifecycle

- `src/modules/projects/project_file.rs::StagedMetadata::prepare`.
- `src/modules/projects/project_file.rs::TemporaryFile`.
- `src/cli/commands/server.rs::matches_server`.

Các hàm này bảo vệ root confinement, atomic write, executable/PID verification hoặc cleanup; không được suy luận dead code từ caller count.

### Chat persistence và recovery

- legacy/headless chat output;
- timeline/checksum/CAS và timeline reconciliation;
- checkpoint/continuation sidecar và recovery;
- message-file persistence;
- session locking và lifecycle guards.

Đây là các boundary để giữ transcript, integrity evidence, crash recovery, compatibility và không replay effect đã chạy. `TIMELINE_CONFLICT` cũng không được xử lý bằng cách xóa timeline/checksum hoặc cắt dữ liệu tùy tiện.

### Agent/MCP/runtime bridges

- native connection, `ChatMcp`, `AgentRunner`, `AnthropicStream`;
- native/MCP/agent bridge;
- MCP registry/server dispatch;
- `response_bytes` response-size guard.

Module-level `#[allow(dead_code)]` trong `src/modules/agent/mod.rs` không phải giấy phép xóa cả module. Gỡ suppression từng phần chỉ sau targeted compilation chứng minh symbol thực sự không còn cần.

### Legacy policy repair và parser adapters

- `ensure_code_search_project_policy` trong persistence — sửa row cũ thiếu policy và phải giữ wildcard deny.
- parser adapters và `event_relative_path` — compatibility/normalization boundaries.

## 7. Lộ trình cleanup theo phase

### Phase 0 — Inventory và guard

- Chốt exact caller/reference search cho bốn DELETE CANDIDATE.
- Ghi lại feature flags, binary targets, integration tests và public CLI surface.
- Không xóa security/persistence/recovery boundary.

### Phase 1 — Dead/no-op cleanup nhỏ

- Xử lý `list_value`, `supervised`, `layout_transcript` theo từng patch độc lập.
- Với `Status`, áp dụng product decision trước; nếu remove thì xóa toàn bộ surface đồng bộ.
- Mỗi patch chạy format, compile all targets và targeted tests.

### Phase 2 — Behavior stubs

- Quyết định `Status` và `::retry`.
- Nếu implement, viết contract/test trước khi code.
- Với retry, bắt buộc kiểm tra idempotency, lock, timeline/CAS và không replay tool/effect.

### Phase 3 — Low-risk deduplication

- Xác minh `ChatTransport::round` rồi xóa hoặc hợp nhất response helper.
- Giữ bounded response cap và error mapping như hiện tại.
- Không trộn thay đổi provider context/session-limit vào patch này.

### Phase 4 — Search/index query refactor

- Gộp metadata snapshot.
- Chọn parser một lần.
- Batch related retrieval.
- Bổ sung benchmark/query-count evidence và tests cho project isolation, stale/current publication, deterministic ordering, unsupported parser và `tests` relation contract.

### Phase 5 — Final audit

- Search lại toàn bộ deleted symbols và `allow(dead_code)` liên quan.
- Review diff để đảm bảo không chạm auth, path policy, atomic file, lock, timeline/checkpoint/continuation hoặc compatibility boundary ngoài scope.
- Chạy full validation và ghi rõ local/CI evidence.

## 8. Validation plan

Tối thiểu cho mỗi code cleanup patch:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Targeted theo phạm vi:

- parser cleanup: parser/skills tests;
- CLI/TUI cleanup: CLI tests và compile binary;
- agent transport: agent/provider tests với fake provider, không gọi provider thật;
- search/index: worker, search_code, search_api và phase validation scripts;
- lifecycle/persistence: chat session, timeline/checkpoint/continuation tests.

Báo cáo riêng passed, failed và ignored tests. Local validation không thay thế remote CI evidence. Không dùng credential thật hoặc provider call có phí để xác nhận cleanup.

## 9. Non-goals và nguyên tắc an toàn

- Không xóa source chỉ dựa trên `grep`/caller count đơn lẻ.
- Không refactor cleanup cùng lúc với sửa session-limit, timeline integrity hoặc lock race nếu không có test boundary riêng.
- Không xóa transcript, timeline, checkpoint, continuation hoặc legacy output chỉ để giảm code.
- Không đổi CLI behavior ngầm; command removal/implementation cần product decision.

## 10. Audit riêng cho test code

### 10.1 Hiện trạng đã kiểm tra

Repository có nhiều lớp test, không chỉ một thư mục `tests/`:

- unit test inline trong `src/**` dưới `#[cfg(test)]`;
- test module tách riêng trong `src/**/tests.rs`, `*_tests.rs` và thư mục con;
- integration test Rust dưới `tests/*.rs`;
- subprocess/CLI test khởi chạy binary thật;
- HTTP/loopback fixture và fake provider/server;
- Python harness trong `tests/support/*.py`;
- benchmark hoặc validation test;
- fixture/helper dùng chung;
- file backup hoặc bản sao không chắc được Cargo compile, ví dụ `tests/db010_auth.rs.backup`.

Kết quả inventory hiện tại cho thấy khoảng 73 file có `#[cfg(test)]` và ít nhất 54 file có test macro trong phần index đã quét. Đây là inventory định hướng, không phải số lượng test PASS. `code_search` chưa tìm thấy `#[ignore]` theo pattern chuẩn trong `src` và `tests`; vẫn phải kiểm tra bằng Cargo output và exact search các biến thể như `ignore`, `#[cfg(feature = ...)]`, subprocess skip hoặc test bị loại bởi target/feature.

Các test đã được xác nhận là boundary cần bảo vệ, không được xem là code thừa chỉ vì nhiều fixture/helper:

- context projection/session-limit: `src/modules/chat_sessions/service/context_tests.rs`;
- timeline/checksum/recovery/checkpoint/continuation;
- TUI cursor/history/transcript và CLI session lifecycle;
- auth, credential, path confinement và project isolation;
- MCP/native/agent bridge và response limits;
- server PID/executable verification, shutdown và log rotation;
- search/index parser, publication, stale/current và relation semantics.

### 10.2 Phân loại bắt buộc trước khi sửa test

Mỗi test, helper, fixture hoặc file test phải được gắn một loại trước khi xóa/sửa:

- **KEEP — CONTRACT**: bảo vệ behavior người dùng hoặc API/CLI contract.
- **KEEP — SECURITY**: auth, authorization, secret handling, path confinement, project isolation, SSRF/host policy hoặc response-size limit.
- **KEEP — PERSISTENCE/RECOVERY**: migration, transaction, atomic write, timeline checksum/CAS, checkpoint, continuation, crash recovery, idempotency hoặc lock lifecycle.
- **UPDATE — CONTRACT CHANGED**: production behavior đã đổi có chủ đích; sửa assertion/fixture theo contract mới, không xóa test chỉ vì đang fail.
- **MERGE — DUPLICATE**: nhiều test chứng minh cùng một behavior với fixture/assertion gần như giống nhau; giữ test đại diện tốt nhất và hợp nhất boundary khác biệt.
- **DELETE CANDIDATE — ORPHAN**: test/fixture/helper không còn production symbol, target, feature hoặc command tương ứng.
- **DELETE CANDIDATE — BACKUP**: bản sao như `.backup`, `.old`, generated output không được Cargo chạy; xác nhận không được script/CI gọi trước khi xóa hoặc chuyển ra ngoài source tree.
- **QUARANTINE — FLAKY/ENVIRONMENTAL**: phụ thuộc timing, cổng, process, DB state, network, filesystem hoặc provider; không được xóa để làm xanh CI. Phải làm deterministic hoặc ghi rõ prerequisite.
- **MISSING COVERAGE**: production boundary có thay đổi nhưng chưa có test observable tương ứng.
- **IGNORED/UNRUN**: test không chạy mặc định do `#[ignore]`, feature, target, filter, environment hoặc subprocess harness; không gọi là PASS.

Không được đánh dấu `DELETE CANDIDATE` chỉ vì test có `unwrap`, tạo DB trực tiếp, dùng `assert_eq!`, có tên cũ hoặc không được gọi như function production. Test là entrypoint do test runner gọi; phải kiểm tra test registration và Cargo target.

### 10.3 Quy trình inventory test đầy đủ

Thực hiện theo thứ tự sau, ghi kết quả vào báo cáo cleanup:

1. **Liệt kê test target**: đọc `Cargo.toml`, `[[test]]`, `[[bench]]`, feature, binary và workspace target; liệt kê `src` test module, `tests/*.rs`, Python/ shell harness và test script CI.
2. **Liệt kê test được đăng ký**: dùng `cargo test --all-targets -- --list` và lưu output; không suy luận test tồn tại chỉ từ tên file.
3. **Liệt kê test bị loại**: chạy từng feature/target cần thiết; kiểm tra `#[ignore]`, `cfg`, environment guard, process/database prerequisite và test filter.
4. **Map test với production path**: từ mỗi nhóm test truy ngược handler/service/parser/CLI command thực tế. Nếu test chỉ kiểm tra helper đã bỏ khỏi production path thì xếp `UPDATE` hoặc `DELETE CANDIDATE`.
5. **Map fixture/helper**: tìm caller trong test tree, xem helper có tạo state/cleanup/authorization/fixture semantics đặc biệt hay chỉ lặp code.
6. **Đối chiếu lịch sử thay đổi**: khi assertion còn nhắc API, command, schema, error code hoặc output cũ, kiểm tra commit/migration/documentation liên quan trước khi sửa.
7. **Ghi evidence**: mỗi kết luận phải có file, test name, production symbol, command đã chạy và lý do giữ/sửa/xóa.

### 10.4 Dấu hiệu test không còn phù hợp

Kiểm tra các dấu hiệu sau, nhưng mỗi dấu hiệu chỉ là tín hiệu điều tra chứ chưa đủ để xóa:

- test gọi command/API không còn tồn tại hoặc fixture giả response schema cũ;
- assertion kiểm tra text/prompt/JSON field đã đổi mà behavior contract không còn yêu cầu;
- test gọi private helper đã bị thay bằng production path khác;
- fixture có provider/model/tool name, endpoint, migration hoặc error code không còn trong runtime;
- test dùng snapshot/checksum/sequence hard-code không còn đúng schema;
- test kiểm tra thứ tự HashMap, thời gian thực, PID/cổng ngẫu nhiên hoặc output không deterministic;
- nhiều test lặp cùng setup và assertion nhưng không thêm boundary mới;
- helper có caller count bằng zero sau khi test target/feature được xác nhận;
- file `.backup`, `.old`, generated hoặc copied test không nằm trong Cargo target;
- test luôn bị skip, timeout, panic vì environment hoặc chỉ chạy trên máy riêng;
- test assertion implementation detail thay vì kết quả quan sát được;
- test pass dù production path không thực sự được gọi, ví dụ fake fixture tự trả kết quả mà không kiểm tra request/command;
- test không kiểm tra cleanup, project scope, lock release hoặc child-process termination sau khi chạy.

### 10.5 Hướng dẫn theo nhóm test

#### Unit và parser tests

- Giữ input boundary, malformed input, empty input, Unicode, giới hạn kích thước và error mapping.
- Xóa test helper chỉ kiểm tra implementation detail khi production contract đã được test ở boundary cao hơn.
- Không bỏ test parser chỉ vì parser adapter trông legacy; parser compatibility là evidence cho index correctness.
- Với `list_value` hoặc helper dead candidate, trước tiên kiểm tra test có gọi trực tiếp không; nếu test là caller duy nhất thì phải quyết định giữ helper hay chuyển test sang parser production path.

#### CLI/TUI tests

- Ưu tiên subprocess/PTY hoặc fake HTTP kiểm tra binary thật cho command routing, input, cursor, history, session command, output và exit code.
- Test renderer thuần có thể giữ cho wrapping/cursor/viewport, nhưng không được coi là bằng chứng đủ cho terminal behavior nếu không có PTY/TUI smoke.
- Khi output/cursor thay đổi có chủ đích, cập nhật expected contract; không nới assertion thành `contains` quá rộng để che regression.
- Mỗi test process phải có timeout, `kill_on_drop`/cleanup tương đương và không được kill process người dùng ngoài fixture.
- Kiểm tra cả non-TTY/headless path nếu CLI vẫn hỗ trợ path đó.

#### Chat session, context và lifecycle

- Giữ test lock/session busy, request identity, pending/completed/failed state, progress read-only, cancel, retry contract và final persistence.
- Giữ test context projection: recent exchanges, tool call/result grouping, current prompt, history không bị mutate, byte/token budget và error distinctness.
- Với timeline/checkpoint/continuation, phải test checksum/sequence/CAS, incomplete commit, stale checkpoint, recovery và không replay side effect.
- Không xóa test chỉ vì failure là `TIMELINE_CONFLICT`; đó là integrity evidence cần điều tra.

#### Auth, filesystem và server lifecycle

- Giữ project isolation, authorization denied/allowed, credential permissions/atomic write, path traversal/confinement, PID/executable matching, restart/stop/shutdown và log rotation.
- Test dùng token/secret synthetic; không đưa credential thật vào fixture hoặc log.
- Không hợp nhất test auth chỉ vì setup giống nhau nếu mỗi test bảo vệ một permission/error boundary khác nhau.

#### MCP/agent/provider tests

- Dùng fake provider, fake MCP hoặc bounded loopback; không gọi provider trả phí trong cleanup validation.
- Giữ tool allow/deny, malformed input, snapshot stale, project mismatch, response-size cap, cancellation, stream termination và error mapping.
- Nếu test có nhiều scenario trong một file, chỉ merge khi giữ nguyên matrix input/output và failure classification.
- Không xóa test của module có `#[allow(dead_code)]` trước khi chứng minh module không còn runtime/test registration.

#### Search/index/worker tests

- Test qua parser/index/worker production path; không insert relation trực tiếp bằng SQL để giả vờ đã test parser hoặc reconciliation.
- Giữ project scope, idempotency, current/stale/deleted evidence, publication guard, deterministic ordering, unsupported language skip, relation direction/type và worker commit-before-complete.
- Benchmark/query-count test phải tách khỏi correctness test; ngưỡng hiệu năng cần ghi environment và không biến benchmark flaky thành PASS/FAIL tuyệt đối nếu không có baseline ổn định.

#### Integration/subprocess/Python harness

- Xác định rõ test nào chạy server thật, fixture server, child CLI hay chỉ gọi function.
- Tất cả child process, server, socket, temp root và DB row phải có cleanup trong success và failure path.
- Không dùng `env`/HOME/token của người dùng; dùng `env_clear` hoặc environment allowlist khi test security-sensitive.
- Timeout phải bao phủ mọi wait; lỗi phải in stderr/log bounded để chẩn đoán mà không lộ secret.
- Python harness đọc dữ liệu untrusted phải chạy isolated và không được coi file support là production code.

### 10.6 Quy trình sửa hoặc xóa một test

Mỗi thay đổi test phải đi theo một patch nhỏ:

1. Ghi test name, production contract và phân loại hiện tại.
2. Chạy test ở trạng thái trước sửa; nếu không chạy, ghi rõ lý do.
3. Xác định nguyên nhân: production regression, test stale, fixture lỗi, environment thiếu hay flakiness.
4. Nếu contract đổi có chủ đích, sửa test để assert behavior mới và thêm migration/compatibility evidence nếu cần.
5. Nếu xóa, chứng minh test không được đăng ký hoặc boundary đã được test đầy đủ ở lớp khác; kiểm tra helper/fixture không còn caller.
6. Nếu merge, chứng minh các boundary/error case vẫn còn và tên test mới phản ánh phạm vi.
7. Nếu flaky, làm deterministic bằng clock/port/seed/fake/timeout/isolated temp root; không tăng timeout vô hạn hoặc retry test để che lỗi.
8. Chạy targeted test, compile all targets và test suite liên quan.
9. Chạy lại `cargo test --all-targets -- --list` để xác nhận registration thay đổi đúng.
10. Review diff: không làm mất security, persistence, recovery, isolation hoặc failure evidence.

### 10.7 Validation bắt buộc cho test cleanup

```bash
cargo fmt --check
cargo check --all-targets
cargo test --all-targets --no-fail-fast -- --test-threads=1
cargo test --all-targets -- --list
```

Với test thay đổi thuộc integration/subprocess:

```bash
cargo test --test <target> -- --nocapture --test-threads=1
```

Với test có Python harness, chạy bằng Python isolated mode (`python3 -I`) và truyền binary/path bằng argument; ghi prerequisite DB, port, environment và output. Với TUI, dùng PTY/tmux smoke tách khỏi unit test renderer. Với search/index/worker, chạy targeted suites và validation scripts; báo cáo query-count/benchmark evidence riêng.

Mỗi báo cáo phải tách rõ:

- **PASS**: test thực sự chạy và xác nhận contract;
- **FAIL**: test chạy nhưng lỗi;
- **IGNORED/NOT RUN**: không chạy do filter, feature, target hoặc prerequisite;
- **FLAKY/QUARANTINED**: kết quả không ổn định, có reproduction và issue;
- **REMOVED/UPDATED**: test đã thay đổi, kèm lý do và boundary thay thế.

Không gọi `ignored`, `not run`, hoặc `compile-only` là PASS. Local test không thay thế remote CI evidence.

### 10.8 Phase dành riêng cho test cleanup

- **Test Phase 0 — Inventory**: lập danh sách target/test/fixture/helper và trạng thái chạy.
- **Test Phase 1 — Boundary preservation**: đánh dấu test security, isolation, persistence, recovery, lifecycle và compatibility là KEEP.
- **Test Phase 2 — Stale/duplicate review**: tìm test gọi API/output cũ, backup file, helper mồ côi và duplicate scenario; chưa xóa hàng loạt.
- **Test Phase 3 — Determinism**: sửa timing, random, port, DB cleanup, process lifecycle và output assertion; tách benchmark khỏi correctness.
- **Test Phase 4 — Contract update**: cập nhật test theo behavior production đã được chốt; thêm missing coverage trước khi xóa test cũ.
- **Test Phase 5 — Cleanup**: xóa từng test/helper/file backup theo patch riêng; chạy full validation sau mỗi nhóm.
- **Test Phase 6 — Final audit**: search lại test name/helper cũ, Cargo registration, ignored/unrun output, changed coverage và báo cáo local/CI evidence.

Không được xóa toàn bộ test theo thư mục hoặc theo tuổi file. Mỗi test bị xóa phải có lý do cụ thể và boundary thay thế hoặc bằng chứng không còn được chạy.

Kết luận: audit hiện đã bao phủ cả source cleanup và test-code cleanup. Hiện có bốn ứng viên dead/no-op đủ mạnh để đưa vào cleanup queue, hai behavior stub cần quyết định, ba nhóm refactor hiệu năng/duplication và một test-cleanup roadmap riêng. Phần lớn code và test có reference thưa nhưng nằm ở security, compatibility, persistence hoặc recovery boundary và phải được giữ nguyên cho đến khi có bằng chứng thay thế tương đương.
