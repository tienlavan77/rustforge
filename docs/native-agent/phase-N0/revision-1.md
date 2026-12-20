# Native Agent — Phase N0, Revision 1: Chốt baseline ACP

Nguồn: [Kế hoạch Native Agent](../../native-agent/plan.md), mục **Phase N0 — Freeze ACP baseline**. Đây là hướng dẫn thực hiện; chưa phải báo cáo test.

## Mục tiêu và phạm vi

Ghi nhận trạng thái ACP **trước khi sửa code native Anthropic/Claude** để N1 trở đi có mốc so sánh. N0 chỉ kiểm kê, xác nhận routing hiện tại và chạy regression offline. Không sửa source, test, workflow, CLI/config, hoặc behavior ACP; không triển khai native provider, không cài adapter, không gửi prompt live, không quyết định gỡ ACP. Native OpenAI/Codex để sau.

## 1. Ghi nhận baseline trước khi chạy

1. Ghi branch, full `git rev-parse HEAD`, trạng thái staged/unstaged/untracked và phiên bản toolchain. Nếu working tree có thay đổi, giữ nguyên; không stash/reset/checkout để tạo cây sạch. Không dùng HEAD để mô tả nhầm kết quả chạy trên cây có thay đổi.
2. Dùng ForgeRust `code_search` → `code_read(expected_sha256)` để kiểm kê CLI routing, ACP transport, Claude version/discovery guard, runner/namespace, gateway/MCP broker, MCP session/catalog và FileService. Dùng `include_related: true` khi lần theo caller/test. Với helper không được index, đọc chính xác đoạn cần thiết qua `file_read` và ghi rõ giới hạn.
3. Lưu danh sách path và checksum của source/test/config liên quan tại thời điểm chạy, gồm cả file ACP chưa track nếu chúng tham gia build. Kiểm tra lại trạng thái và checksum sau test. Không ghi giá trị biến bí mật, raw prompt, transcript hoặc runtime artifact vào báo cáo.

## 2. Khóa hợp đồng routing

| Backend | Contract giữ nguyên |
| --- | --- |
| `codex` | ACP subprocess do operator chọn qua `FORGERUST_CODEX_ACP`. |
| `claude` | ACP subprocess do operator chọn qua `FORGERUST_CLAUDE_ACP`; giữ nguyên version/discovery fail-closed. |
| `native-anthropic` | Chưa thêm routing ở N0. Khi tích hợp về sau, là backend riêng, không fallback theo hai chiều với ACP. |

Ghi rõ test hiện có chứng minh điều gì: mapping/giá trị cấu hình thiếu hoặc sai, handshake/session/cancel/cleanup trong phạm vi fixture, project binding/catalog MCP, và các refusal tương ứng. Nếu test hiện tại chưa bao phủ một hành vi thì ghi `NOT VERIFIED`; không suy từ Codex sang Claude hoặc sửa assertion để baseline xanh.

## 3. Chạy baseline offline

Chuẩn bị prerequisite local cho những suite được chọn (ví dụ MariaDB disposable và bubblewrap/Python nếu suite yêu cầu). Chỉ dùng tài nguyên test do lượt chạy sở hữu. Báo `BLOCKED` nếu prerequisite bắt buộc không có; không tắt isolation hay dùng database nghiệp vụ để chạy tiếp.

```bash
cargo fmt --all --check
git diff --check
CARGO_INCREMENTAL=0 cargo check --all-targets
CARGO_INCREMENTAL=0 cargo test --lib agent -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_acp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_mcp -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_runner_live -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test agent_claude_contract -- --test-threads=1
CARGO_INCREMENTAL=0 cargo test --test file_read -- --test-threads=1
```

N0 dùng `cargo fmt --all --check` vì baseline không được ghi lại source. Nếu format fail, ghi đúng failure; không tự chạy `cargo fmt --all` trên cây đang chốt. Các phase có sửa Rust thực hiện cặp `cargo fmt --all && cargo fmt --all --check` theo kế hoạch chung. Không truyền `--include-ignored` hoặc `--ignored` ở N0; giữ nguyên các live test opt-in. Full serial regression trên source cuối vẫn là gate ở kế hoạch chung, không thay bằng các suite targeted của N0.

## 4. Báo cáo và điều kiện sang N1

- Ghi HEAD, working tree/checksum baseline, toolchain và prerequisite; tách exit code, số pass/fail/ignored và lý do blocked theo từng lệnh.
- Ghi phạm vi đã xác minh cho `codex` và `claude`; giữ nguyên trạng thái live/discovery của ACP theo báo cáo hiện có. Remote CI cũ chỉ áp dụng cho SHA đã chạy; N0 không commit/push hay chạy Remote CI mới.
- **N0 PASS** khi baseline nhận diện được, các gate offline bắt buộc pass, routing ACP đã được đối chiếu và source/test không đổi. Nếu có fail hoặc thiếu prerequisite, ghi `FAIL`/`BLOCKED` và nguyên nhân; không nhận N0 là PASS chỉ vì đã viết tài liệu.
- **Bàn giao N1:** dùng baseline để đối chiếu regression khi thêm shared native contracts. Giữ ACP Codex/Claude nguyên trạng; chỉ xem xét giữ hay gỡ ACP sau khi native hoàn tất nghiệm thu.
