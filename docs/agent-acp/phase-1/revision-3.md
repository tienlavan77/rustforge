# Agent ACP — Phase 1, Revision 3: Hoàn thiện guard direct và kiểm chứng live có kiểm soát

> Đầu vào: `docs/agent-acp/phase-1/report.md` đến Revision 2 và `revision-2.md`. Trạng thái đầu vào: **PARTIAL**. Tài liệu này là hướng dẫn triển khai tiếp theo; chưa tự động cài adapter, đăng nhập, gửi prompt thật hoặc nới guard.

## 1. Kết luận từ report hiện tại

Revision 2 đã đạt bằng chứng local mạnh:

- transport ACP protocol 1, frame/prompt/session guard, text flush và response identity;
- cancel notification, timeout, process-group cleanup fixture và scratch cleanup;
- 5 unit tests, integration CLI test và full serial run **394 passed / 0 failed / 1 ignored**, exit 0;
- missing config, relative executable và profile chưa đủ isolation bị từ chối trước spawn.

Không được lặp lại hoặc nâng mức các bằng chứng này thành live capability. Ba gap còn mở:

1. Codex direct và Claude Code direct chưa có live completion/stream/cancel trong profile isolation/auth đã được duyệt.
2. Marker ngoài scratch chưa có bằng chứng bị OS-level boundary chặn; process descendant tách session, subreaper/cgroup và Ctrl-C qua CLI chưa được nghiệm thu.
3. Phân loại live version/auth/connection chưa đầy đủ; Claude ACP tham khảo yêu cầu version cao hơn binary hiện có. Remote CI chưa chạy trên source ACP hiện tại.

## 2. P0 — Đóng contract và profile trước khi chạy live

1. Xác minh lại bằng source upstream đúng revision các capability của ACP SDK 5.8.0, Codex ACP 2.13.0/Codex 0.175.0 và Claude ACP 0.117.0/Claude Code 2.1.314. Không dùng package tham khảo để suy rằng binary hiện tại tương thích. Đặc biệt chốt protocol version, `session/cancel`, auth source, tool/filesystem permission, required Claude version và endpoint direct.
2. Duy trì adapter executable absolute path do operator cấu hình. Không thêm flag bypass, không nhận command/URL/key từ prompt. Nếu version hiện tại không đạt minimum, trả lỗi `unsupported_version` trước spawn và ghi rõ version đã phát hiện nhưng không log secret/path nhạy cảm.
3. Tạo capability profile bất biến theo backend:
   - `direct_text_only`: không MCP, không filesystem/terminal/tool ngoài cần thiết, không project root;
   - `live_direct`: chỉ mở sau khi có isolation, auth và version evidence;
   - mọi profile chưa đạt là `BLOCKED`, không tự fallback sang cwd thật.
4. Ghi operator consent trước live run: backend, adapter/version, endpoint direct, loại prompt mẫu, dữ liệu được gửi, ước tính chi phí và thời điểm cleanup. Prompt không chứa source, diff, token hoặc secret. Không chạy gateway trong Phase 1.

## 3. P0 — Cô lập OS-level và quản lý process

Scratch `FileService` trong `.forgerust/tmp/agent-<uuid>` là nơi làm việc, **không phải sandbox**. Muốn mở live profile phải chọn và chứng minh một runner phù hợp (OS sandbox/container/VM hoặc cơ chế isolation chính thức của adapter):

- chặn đọc marker ngoài scratch, repo, home và secret store không được cấp phép;
- chặn ghi ngoài scratch và dọn artifact sau success/error/timeout/cancel;
- chặn shell/filesystem/MCP/tool ngoài allowlist; không tự approve permission;
- network egress chỉ tới endpoint direct đã duyệt, không redirect/endpoint override tùy ý;
- không truyền credential vào MCP child, prompt, stdout/stderr, log hay repo;
- launcher sở hữu process group/cgroup; thu hồi descendants kể cả khi adapter spawn child hoặc tự tách session, trong giới hạn nền tảng được chứng minh.

Nếu ForgeRust chưa có runner này, **không triển khai live bằng cách gọi `Command` trên host**. Bổ sung abstraction `AgentRunner`/supervisor để policy kiểm tra trước spawn; profile không có implementation trả `profile_unavailable`. Không dùng test marker, temp cwd hay `env_clear` như bằng chứng OS isolation.

## 4. P1 — Sửa và kiểm thử transport/runtime

- Giữ JSON-RPC ACP protocol 1 và các guard đã pass; không đổi SDK/transport nếu không có defect evidence.
- Dùng session identity và request ID để lọc update; flush từng delta; chỉ `end_turn` là success; `cancelled`, EOF, timeout, malformed frame, backend error và protocol mismatch là kết quả khác.
- Khi hủy: gửi đúng `session/cancel` notification nếu contract hỗ trợ, chờ bounded grace period, sau đó runner thu hồi toàn process tree. Chỉ claim adapter acknowledgement khi có event/response evidence phù hợp; nếu không có thì ghi `cancel_requested` + `cleanup_completed`.
- Khống chế frame khi đọc trước allocation, prompt 32 KiB, output/timeout/buffer; không đưa raw JSON/stderr/control sequence/bidi vào terminal hoặc log. Preserve text stream nhưng không biến text đã nhận thành success khi turn chưa kết thúc.
- Thêm test cho: adapter spawn child rồi child tách process group; runner kill/cgroup cleanup; Ctrl-C thật qua PTY; version/auth error classification; runner unavailable refusal; scratch cleanup sau mọi nhánh. Nếu nền tảng không chứng minh được một case, giữ `NOT VERIFIED`.

## 5. P1 — Live smoke theo từng backend

Chỉ chạy sau khi operator cấu hình executable/version/auth profile và duyệt prompt mẫu:

### Codex direct

- Kiểm tra `codex-acp --version`/binary thực tế và tương thích Codex CLI; dùng profile `live_direct` đã pass isolation.
- Một run hoàn tất: quan sát ít nhất hai text delta trước completion, kiểm tra `end_turn`, exit code và cleanup.
- Một run hủy khi đang stream: gửi Ctrl-C qua PTY, kiểm tra cancel/cleanup bounded và không còn process/artifact thuộc run. Không xem text partial là success.

### Claude direct

- Trước khi chạy, xác nhận Claude Code đạt minimum của Claude ACP tham khảo hoặc đánh dấu `BLOCKED/unsupported_version`; không tự nâng cấp global binary.
- Với profile đủ điều kiện, lặp hai ca hoàn tất và hủy như Codex. Không dùng auth store của người dùng nếu chưa có consent và cơ chế mount cô lập.

Mỗi kết quả phải ghi backend, adapter revision, protocol, profile, dữ liệu đã gửi ở dạng không nhạy cảm, event milestones, exit code và cleanup. Không ghi key, absolute secret path, raw transcript hoặc stderr thô.

## 6. P1 — Validation và báo cáo

Sau source change cuối, chạy tuần tự không có Cargo process cạnh tranh:

```text
cargo fmt --all --check
CARGO_INCREMENTAL=0 cargo check --all-targets
git diff --check
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi riêng passed/failed/ignored, exit code, disposable schema nếu có, process/scratch cleanup và remote CI exact SHA/run. Test ignored vẫn là ignored; không xóa `#[ignore]`. Nếu full run bị interrupt/timeout hoặc source chưa commit/push, ghi `NOT VERIFIED`/`NOT RUN`, không thay bằng targeted PASS.

Append vào `report.md`: source/checksum evidence sau edit; mock/offline; Codex live; Claude live; isolation; cancel; local regression; remote CI; blocked/unsupported. Nếu thiếu runner isolation, một backend live, Ctrl-C OS, hoặc remote CI thì Phase 1 vẫn **PARTIAL**. Không mở Phase 2 MCP/renderer, Phase 3 gateway hay Phase 4 overlay trong revision này.
