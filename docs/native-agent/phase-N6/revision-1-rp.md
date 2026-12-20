# Phase N6 — Revision 1 Report

Ngày cập nhật: 2026-12-12.
Plan SHA-256: `36c1f9df7de81c22bafef113b80d4df3369a03d85eaa3c8124669616d914dd70`.

**Cấu hình gateway: PASS offline. Native live smoke: PASS. N6 đầy đủ: PARTIAL/BLOCKED vì chưa nghiệm thu ba ca A/B/C.**

## Tóm tắt báo cáo trước

N5 đã PASS offline (12 test mục tiêu của lượt trước). Lượt chuẩn bị N6 đã build binary workspace và smoke help thành công, ghi nhận workspace dirty và không gửi HTTP. Sau đó operator xác nhận dùng API bên thứ ba, yêu cầu sửa để có thể đặt thông tin trong một file env. Cấu hình gateway được triển khai theo chỉ dẫn mới này, thay yêu cầu chỉ endpoint Anthropic chính thức ở kế hoạch N6 cũ. Sau khi actor Admin và project 10 được export trong terminal, đã chạy một smoke live không gọi tool và nhận phản hồi OK.

Báo cáo trước chứa manifest source và binary trước patch; snapshot đó đã cũ. Không dùng SHA binary cũ làm evidence cho source mới. Chưa có live result để kế thừa.

## Đã triển khai theo yêu cầu bổ sung

- Thêm `FORGERUST_NATIVE_CONFIG_FILE`: chỉ đọc file host được chỉ định bằng path tuyệt đối, qua `FileService::read_control_plane_env`. Không tự dò `.env` tại cwd, không tạo global settings, không dùng shell source, không sửa environment process.
- Chỉ native load file này; route ACP vẫn độc lập. Process environment ưu tiên hơn file; giá trị rỗng vẫn bị kiểm tra, không âm thầm fallback.
- File có thể chứa `ANTHROPIC_API_KEY`, `FORGERUST_CLAUDE_MODEL`, `FORGERUST_CLAUDE_BASE_URL`, `FORGERUST_NATIVE_PROTOCOL`, `FORGERUST_NATIVE_ALLOWED_MODELS`.
- Gateway cần chọn rõ protocol `anthropic-messages`, URL HTTPS đầy đủ kết thúc `/v1/messages`, và allowlist model host cấu hình độc lập (tối đa 32 ID, phân cách dấu phẩy). Model chọn phải thuộc allowlist, không tạo allowlist từ giá trị model được chọn.
- URL có credential, query, fragment, HTTP hoặc path Chat Completions bị từ chối. Không tự chuyển Anthropic sang OpenAI/Bearer auth. Header giữ `x-api-key`, API version pin `2023-06-01`.
- Khi không chọn gateway protocol, giữ nguyên validator N5: endpoint Anthropic chính thức và allowlist model compile.
- Transport tiếp tục không redirect, proxy ngầm hoặc retry. Không đổi wire decoder, turn budget, MCP project binding, staging hay cleanup.
- Mọi lỗi nạp/parse file chuyển thành diagnostic cố định `native_config_invalid`; không in path lỗi parse, key hay nội dung file.
- Actor/project/profile vẫn do host cấp bằng runtime env; file mới hiện chỉ cấu hình provider.
- Thêm hướng dẫn và mẫu không có secret; không tạo file chứa key thật.

## File thay đổi

| File | Nội dung |
| --- | --- |
| `src/cli/commands/agent_native.rs` | NativeConfig, load/load_with qua FileService, precedence và gateway preflight; execute dùng cấu hình mới; test offline |
| `src/modules/agent/anthropic.rs` | host_endpoint cho Messages HTTPS do host chọn; constructor mặc định vẫn pin endpoint chính thức |
| `tests/agent_native_cli.rs` | Test nạp config qua CLI thật; cô lập biến cấu hình native trong test |
| `tests/fixtures/native-agent-config.env` | Config tổng hợp dùng KEY_SENTINEL cho offline, không credential thật |
| `docs/native-agent/phase-N6/native.env.example` | Mẫu để operator điền trên máy |
| `docs/native-agent/phase-N6/gateway-config.md` | Hướng dẫn cấu hình và giới hạn giao thức |
| `docs/native-agent/phase-N6/revision-1-rp.md` | Tổng hợp báo cáo cũ và kết quả patch mới |

Code mới/sửa có mô tả file/function song ngữ. Không thêm dependency hoặc migration, không đổi ACP, không cài lại CLI hệ thống.

## Kiểm thử mục tiêu thực sự chạy

| Lệnh | Kết quả |
| --- | --- |
| `cargo test --lib native_n6_ -- --test-threads=1` | 2 passed / 0 failed / 0 ignored |
| `cargo test --lib production_policy_and_redaction -- --test-threads=1` | 1 passed / 0 failed / 0 ignored |
| `cargo test --test agent_native_cli -- --test-threads=1` | 4 passed / 0 failed / 0 ignored |
| `cargo check --bin forgerust` | PASS |
| `cargo fmt --all`, `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |

**Tổng lượt validation chốt: 7 passed / 0 failed / 0 ignored.** Không cộng test đã chạy lặp khi phát triển. Chỉ chạy target CLI liên quan và hai filter lib, không full suite. Production policy/redaction được chọn vì constructor transport được tách helper; target CLI gồm regression routing/config cũ và ca nạp file mới.

Đã chứng minh: FileService đọc file env tổng hợp thật; thiếu/relative path fail closed; process override; URL/protocol/model/key không hợp lệ bị chặn; CLI thật nạp file rồi dừng trước HTTP khi thiếu project binding; route ACP cũ giữ nguyên. Smoke live đã dùng provider gateway thật với project 10 và actor Admin, không gọi tool, không đọc hoặc sửa file, trả OK và exit 0.

## Hướng dẫn

Xem `gateway-config.md`; mẫu `native.env.example`. Đặt file chứa key ngoài source/index và chmod 600. Export path tuyệt đối:

```bash
export FORGERUST_NATIVE_CONFIG_FILE=/duong-dan-tuyet-doi/native.env
```

Không gửi key vào chat. Tên `BASE_URL` ở đây yêu cầu URL endpoint Messages **đầy đủ**, không chỉ origin hoặc prefix `/v1`. Gateway chỉ có OpenAI-compatible hoặc Bearer auth cần adapter khác, chưa được hỗ trợ bởi patch này.

## Live smoke evidence

Lệnh đã chạy từ binary workspace sau khi file env được chỉ định và actor/project có trong terminal:

`./target/debug/forgerust agent run --backend native-anthropic --prompt 'Connection smoke test only; reply exactly OK; do not call tools or access project files.' --timeout-secs 10`

Kết quả: stdout OK; exit 0; project 10/actor Admin binding PASS; 1 provider request; 0 tool calls; cleanup PASS. Usage/cost không được runtime expose, không suy đoán. Đây chỉ là smoke connectivity/end-turn, không thay thế ca A/B/C.

## Live acceptance còn lại

| Ca N6 | Trạng thái | Evidence |
| --- | --- | --- |
| Smoke kết nối/end-turn | PASS | 1 request, OK, exit 0, 0 tool, cleanup pass |
| A: tìm/đọc/giải thích | BLOCKED | Chưa chạy |
| B: stage/overlay readback | BLOCKED | Chưa chạy |
| C: Ctrl-C sau runtime delta | BLOCKED | Chưa chạy |

Request provider đã gửi: **1 smoke request**. Smoke dùng project 10 hiện hữu, không mutation và không tạo fixture/schema mới. Usage/chi phí: NOT OBSERVED; không suy đoán từ output OK. Checksum fixture không áp dụng vì không đọc/sửa file. Terminal/exit/cleanup smoke: PASS.

Smoke đã xác nhận gateway thực tế chấp nhận một Messages request với model cấu hình và trả end_turn. Chưa xác nhận đầy đủ tool_use/tool_result, overlay, cancellation, usage/chi phí và fixture disposable cho ba ca. File config không tự đồng nghĩa consent tính phí. Khi đã có thông tin và consent, cần tạo fixture disposable, index pipeline bình thường, review prompt/catalog/tool data, bổ sung quan sát delta/correlation/overlay/cleanup nếu cần; không suy bằng chứng chỉ từ stdout hoặc lời model. N6 chỉ PASS khi đủ cả ba ca; không dùng test giả để lấp.

## Source/binary identity

HEAD lúc chuẩn bị: `303bdf1ff7fd5f18fccfe567e387b5e234fa5641`.
Workspace dirty, có source native untracked và thay đổi phase trước; HEAD không phải exact source binary.
Binary workspace sau build của target integration: `target/debug/forgerust`.
SHA-256: `f86c32d75a2508da5a8f6c26a62d08faca0a6c246c01bf703bfc7ac7fea40b0f`.

Source chốt đã đọc qua FileService và kiểm tra lại qua code_search/code_read khi có symbol index:

- agent_native.rs: `23c935a66224351b5d15377679654b94e5ed6430a1a6cf5fb0e1e9c10f647d36`.
- anthropic.rs: `2b34f3684220eeadd879386f4745f710cc6d0a79c3c5b3e10ffeb85737362a0c`.
- tests/agent_native_cli.rs: `610761b0bb438f485ee33ca7407746058344236f5c4b6f40ee91161dbe222984`.

Code/read/env-example/report qua FileService; build/format/test bằng Cargo. Không đọc hoặc lưu key thật. Full suite, Remote CI, commit/push và cài lại CLI: **NOT RUN**; live provider chỉ chạy đúng 1 smoke request được ghi ở trên.
