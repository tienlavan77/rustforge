# Kế hoạch tool test Node.js qua chat-MCP

Ngày: 2026-12-20. Trạng thái: **PLANNED — chưa code**.

## 1. Mục tiêu và phạm vi

Agent trong terminal ForgeRust và client API dùng chung tool server để chạy test Node.js của project. Thêm hai tool tên ngắn `node`, `npm`, tương tự `cargo` và `git`; không tạo runtime chat khác và không yêu cầu approval riêng cho từng lần chạy khi policy đã cấp execution.

Phạm vi đầu tiên:

- Node built-in test runner: `node --test`, chọn file, lọc tên test và concurrency.
- npm scripts: `npm test`, `npm run test:unit` hoặc script test khác tồn tại trong package.json.
- Truyền argv thật tới runner, trả exit code/output và evidence, hiển thị timeline.
- Chạy trên nội dung disk. Overlay phải commit xuống disk trước nếu muốn test thay đổi staged.
- Chưa thêm install/ci/update/publish, arbitrary JavaScript execution (`node -e`), npx, yarn, pnpm, dev server hoặc watch mode. Thiếu dependencies trả lỗi để agent báo owner, không tự cài.

## 2. Các cách chạy thường gặp

| Lệnh thực tế | Trường hợp | Mapping tool |
|---|---|---|
| `node --test` | Node tự tìm test theo version runtime | node action=test |
| `node --test tests/math.test.js` | Test file cụ thể | node files |
| `node --test --test-name-pattern=addition tests/math.test.js` | Lọc tên test | node name_pattern |
| `npm test` | package.json scripts.test | npm action=test |
| `npm test -- --runInBand` | Jest chạy tuần tự | npm args |
| `npm test -- --run` | Script Vitest được project cấu hình | npm args |
| `npm run test:unit -- --coverage` | Script test:unit có sẵn | npm action=run |

Agent đọc package.json để chọn lệnh đúng framework; không tự thêm `--runInBand` cho Vitest hoặc giả định mọi project dùng cùng runner. Đối số sau `--` do script/framework xử lý. Npm có thể chạy pretest/posttest và script có thể gọi shell: execution này dùng quyền OS của server, không phải sandbox OS.

## 3. Đối chiếu production path hiện tại

Đã khảo sát `execution::run` bằng project-bound code_search → code_read; các điểm đăng ký tiếp theo được đối chiếu bằng tìm kiếm trực tiếp có phạm vi. Khi implementation phải tiếp tục code_search → code_read ở từng symbol thay đổi.

- `src/modules/tools/execution.rs`: dựng argv cargo/git, lấy root qua FileService, env allowlist, capture 64 KiB mỗi stream. Timeout mặc định 295 giây; riêng cargo test all-targets là 30 phút.
- `src/modules/mcp/chat_session.rs`: outer timeout 5 phút, riêng cargo all-targets 31 phút; cần đồng bộ khi thêm Node/npm.
- `src/modules/mcp/chat_capabilities.rs`: execution catalog hiện gồm cargo/git.
- `src/modules/mcp/registry.rs`, `server.rs`, `persistence.rs`: handler mapping, schema, dispatch, capability và persisted registry validation.
- `src/cli/commands/chat_session/live_wait.rs`: nhãn tiến độ và command summary cargo/git.

Gap cần giải quyết trước khi nghiệm thu cancel: `kill_on_drop` và `child.kill()` hiện chỉ chứng minh kill child trực tiếp. Không được tuyên bố cleanup npm process tree hoàn tất nếu chưa có implementation và test descendant.

## 4. Contract tool

### 4.1 node

```json
{"action":"test","cwd":"server","files":["tests/math.test.js"],"name_pattern":"addition","concurrency":2}
```

- action bắt buộc, chỉ nhận `test`.
- cwd tùy chọn, mặc định `.`, relative từ root project.
- files tùy chọn, tối đa 64 file relative từ cwd; không nhận glob tự mở rộng, absolute path hoặc đường dẫn thoát root. Agent dùng tool tìm file trước khi chọn.
- name_pattern tùy chọn, tối đa 512 ký tự; truyền một argv `--test-name-pattern=...`, không shell interpolation.
- concurrency tùy chọn, integer 1–16, truyền `--test-concurrency=N`; không truyền thì giữ mặc định Node.
- argv: `node --test [flags] [files...]`, đặt flag trước file; file bắt đầu bằng `-` bị từ chối để tránh option injection.
- additionalProperties=false; sai kiểu, null không được hỗ trợ hoặc field không đúng phải trả lỗi, không silently default.
- Node runtime không hỗ trợ flag trả lỗi thực tế kèm version nếu thu thập được; không âm thầm đổi hành vi.

### 4.2 npm

```json
{"action":"test","cwd":"ui","args":["--runInBand"]}
```

```json
{"action":"run","script":"test:unit","cwd":"ui","args":["--coverage"]}
```

- action=test: không nhận script, ánh xạ `npm test [-- args...]`.
- action=run: bắt buộc script; chỉ nhận `test` hoặc tên bắt đầu `test:`; kiểm tra có chuỗi script không rỗng trong package.json ở cwd.
- args là mảng string, tối đa 64 phần tử, mỗi phần tử tối đa 1.024 byte và tổng tối đa 16 KiB; cấm NUL/control characters. Truyền nguyên từng phần tử sau `--`, không nối thành shell command.
- Không cho caller truyền npm global options như prefix/userconfig, env map, executable hay command string. `--prefix` trong args chỉ là đối số của script, không option npm; contract này không bảo đảm script không đọc/ghi ngoài project.
- Chặn yêu cầu watch rõ ràng (`--watch`, `--watchAll`, `-w` và dạng enable tương ứng). Script tự chạy watch vẫn có thể tồn tại: agent đọc script trước, timeout/cancel là lớp xử lý cuối; không tuyên bố kiểm soát được nội dung arbitrary script.
- Npm lifecycle scripts vẫn hoạt động theo npm; không bật ignore-scripts vì có thể đổi semantics test của project.
- Không tự thêm `--run`, CI=true hoặc tham số framework-specific làm thay đổi test selection. Agent chọn args sau khi đọc cấu hình; stdin đóng để không chờ input terminal.

### 4.3 Cwd, FileService và môi trường

- Giữ project_id/actor/session/profile do server bind, không nhận từ arguments.
- Kiểm tra active project và execution admission trước dispatch như tool thực thi hiện tại.
- Resolve cwd, package.json và selected test files qua FileService; kiểm tra traversal, symlink thoát root, directory tồn tại và file nằm trong scope. Bổ sung API FileService nếu chưa có resolver directory phù hợp, không tự mở đường filesystem ngoài service.
- Cwd dùng canonical directory đã kiểm tra; package.json đọc bounded qua FileService, parse JSON rõ lỗi. Nếu npm có thể tự leo lên package cha thì bắt buộc package.json tại cwd để không vô tình chạy package khác.
- Env dùng allowlist hiện hành được rà soát cho Node/npm; không forward toàn bộ env, JWT, provider keys, NODE_OPTIONS hoặc NPM_CONFIG_* tùy ý. Không đưa credential vào logs. Dependencies phải có sẵn; không gọi network package install.

## 5. Runner, timeout và cancellation

- Tách module mới `src/modules/tools/node_execution.rs` để validate Node/npm và resolve package context. Tái sử dụng subprocess runner trong execution.rs; không nhân đôi capture/timeout/cancel logic.
- Refactor nhỏ execution.rs để nhận command spec nội bộ đã validate (program allowlist, argv, cwd, timeout). Cargo/git giữ nguyên argv và behavior; không cho model truyền command spec.
- Node/npm mỗi invocation tối đa 1.800 giây; outer MCP timeout 1.860 giây, không còn bị wrapper 5 phút cắt sớm. Không giới hạn tổng số round hoặc tổng thời gian work.
- Dùng process group trên nền tảng server hỗ trợ để terminate toàn bộ descendant khi cancel/timeout; chờ reap và drain có giới hạn riêng. Nhận diện cancelled, timeout, cleanup confirmed/unconfirmed khác nhau.
- Cleanup deadline chỉ giới hạn thời gian dọn sau khi dừng, không rút ngắn 30 phút chạy test. Nếu nền tảng chưa hỗ trợ process-tree cleanup thì trả capability/lỗi rõ, không báo cleanup confirmed giả.
- Drop/abort outer future phải đi qua supervisor/guard có khả năng dọn group; chỉ thêm kill khi timeout cục bộ là chưa đủ.
- Không tự retry test khi disconnect/reconnect; reconnect đọc event/result cũ. Restart không replay process chưa biết đã kết thúc hay chưa; ghi interrupted/cleanup unconfirmed theo contract hiện hành.

## 6. Result, lỗi và log

Giữ response execution hiện có, bổ sung field còn thiếu theo contract dùng chung:

```json
{"tool":"npm","action":"test","status":"failed","isError":true,"project_id":10,"cwd":"ui","display_command":"npm test -- --runInBand","argv":["test","--","--runInBand"],"exit_code":1,"stdout":"...","stderr":"...","elapsed_ms":1200,"output_truncated":false,"cleanup":"closed"}
```

- Test exit nonzero là tool result để agent sửa code, không chuyển thành HTTP 502 và không mặc định hướng dẫn agent sửa parameters.
- Sai usage: invalid_action/argument/type/path hoặc script ngoài scope → structured error + usage_ref + đề nghị đọc hướng dẫn rồi gọi lại.
- Phân biệt package_json_missing/invalid, test_script_missing, executable_not_found, spawn_failed, timeout, cancelled và cleanup_unconfirmed; ánh xạ vào AppError/log hiện hành, không làm mất nguyên nhân hoặc tạo HTTP status mới tùy ý.
- Capture giữ tối đa 64 KiB mỗi stdout/stderr, tiếp tục drain phần thừa. Không bắt buộc parse pass/fail count của mọi framework; exit code là nguồn kết luận process.
- Logs dùng service hiện hành qua FileService, correlation session/request/tool_call/invocation; không tạo log writer trực tiếp hoặc nhân đôi raw stdout không giới hạn. Redact trước lưu/trả; không hứa chặn hoàn toàn secret do arbitrary test chủ động in ra.

## 7. File sửa/thêm và thứ tự triển khai

| Đợt | File | Công việc |
|---|---|---|
| 1 | `src/modules/tools/node_execution.rs` (mới) | Typed input, strict validation, Node/npm argv, package/cwd resolution |
| 1 | `src/modules/tools/mod.rs` | Khai báo module |
| 1 | `src/modules/files/service.rs` hoặc module service hiện hữu phù hợp | Bổ sung root-confined directory resolver nếu API hiện tại chưa đáp ứng; test symlink/traversal |
| 2 | `src/modules/tools/execution.rs` | Shared validated runner, process-tree cleanup, timeout/result; giữ cargo/git compatibility |
| 3 | `src/modules/mcp/registry.rs` | Handler Node/Npm, name mapping, usage reference |
| 3 | `src/modules/mcp/server.rs` | Registration/schema/dispatch, Execution capability và các allowlist liên quan |
| 3 | `src/modules/mcp/chat_capabilities.rs` | Thêm node/npm vào execution catalog, không thêm vào read-only |
| 3 | `src/modules/mcp/persistence.rs` | Validate/restore persisted registry và handler mapping; không làm catalog cũ corrupt |
| 3 | `src/modules/mcp/chat_session.rs` | Timeout Node/npm 31 phút; structured usage errors |
| 3 | Timeline/progress validators và capability call sites tìm được | Đối chiếu mọi hardcoded tool list; thêm Node/npm ở đúng layer, không nới quyền tool lạ |
| 4 | `src/cli/commands/chat_session/live_wait.rs` và renderer liên quan | Nhãn Node/npm, argv/cwd và output rút gọn; spinner khi đang chạy |
| 4 | `src/modules/tools/tool-usage/node.md`, `npm.md` (mới) | Ví dụ đúng, tham số, cách chọn framework, lỗi, timeout và giới hạn |
| 5 | `tests/node_execution.rs` (mới) | Fixture subprocess/cwd/output/cancel và project scope |
| 5 | `tests/tool_display.rs`, các test registry/MCP/persistence hiện hữu | Catalog/schema, tool call/result timeline, reopen/reconnect; update expected list có chủ đích |

Đường dẫn thêm/sửa service và renderer phụ phải xác minh bằng code_search khi triển khai; bảng không khẳng định đã có sẵn API hay chức năng cleanup. Tool được registry cũ lưu bền vững có thể cần refresh/sync theo cơ chế builtin registry hiện hành; test và ghi rõ thao tác, không bắt user migrate schema nếu không có schema change thật.

## 8. Giao diện timeline

```text
⠋ npm test -- --runInBand
  │ cwd: ui

✓ npm test -- --runInBand
  │ PASS tests/math.test.js
  └ Exit 0 · 1.2s
```

Giữ command và output sau khi hoàn tất, tool cách nhau một dòng, output dài rút gọn vài dòng và mở transcript như renderer hiện hành. Không đổi thành nhãn chung “project”. API/SSE gửi event từ cùng tool execution; không ghi lại chat text vào timeline thay message file. Không hứa stdout realtime trong đợt này nếu runner chỉ capture khi kết thúc; spinner/start/result phải realtime theo event hiện có.

## 9. Validation và nghiệm thu

1. Unit: exact argv của các ví dụ; args không mất quoting; sai kiểu/field/action; script ngoài allowlist; file bắt đầu `-`; watch options.
2. FileService: cwd mặc định/subdirectory; missing package; malformed JSON; thiếu script; traversal/absolute/symlink escape; cross-project.
3. Process fixture Node built-in: một test pass, một test fail; exit code/output đúng; không đọc raw stdout thành protocol error.
4. Npm fixture package disposable: test/test:unit, truyền args có space, pretest/posttest theo đúng npm; không install hoặc truy cập provider.
5. Lifecycle: test spawn child/grandchild; cancel/timeout không còn descendant, reap đầy đủ; outer abort cũng cleanup; cleanup failure phải báo unconfirmed. Dùng duration ngắn inject trong test, không chờ 30 phút.
6. Output: lớn hơn cap, cả stdout/stderr; không deadlock; truncated flag đúng; output và log qua redaction hiện hành.
7. MCP integration: tools/list và call thật qua production dispatch; policy execution bị từ chối đúng; persisted registry load/sync; Node/npm được timeline validator chấp nhận. Fixture DB dùng schema disposable, không thêm user rác vào DB thật.
8. CLI/API: spinner/start/result, command giữ sau hoàn tất, reopen không mất/nhân đôi tool, test fail vẫn cho agent nhận kết quả để tiếp tục. Test cả profile OpenAI và Anthropic bằng offline provider fixture nếu contract provider bị chạm.
9. Regression targeted: execution cargo/git, registry/persistence/chat timeline/tool display; `cargo fmt --all --check`, `cargo check --all-targets`. Không chạy full project suite cho thay đổi này trừ khi có failure mới cần mở rộng.

Lệnh targeted cụ thể chốt sau khi đặt tên module/test; dự kiến `cargo test --lib modules::tools::node_execution`, `cargo test --lib modules::tools::execution`, `cargo test --test node_execution`, `cargo test --test tool_display` và các registry suite thực sự bị thay đổi. Node/npm không có trên môi trường phải báo NOT RUN/BLOCKED, không skip im lặng rồi ghi PASS; CI cần cài Node/npm trước các ca đó.

Chỉ chốt implementation khi agent gọi được hai tool qua chat-MCP và nhận PASS/FAIL đúng; chốt cancel acceptance riêng khi có process-tree evidence. Build/install CLI sau thay đổi renderer theo yêu cầu owner; cập nhật server binary để load tool mới, không tự restart server đang phục vụ. Báo cáo kết quả vào `node-test-tools-plan-rp.md`, phân biệt targeted/local/live/Remote CI; kế hoạch này không đại diện bằng chứng đã nghiệm thu.
