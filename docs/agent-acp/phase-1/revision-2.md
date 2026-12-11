# Agent ACP — Phase 1, Revision 2: Cô lập adapter và hoàn tất kiểm chứng direct

> Đầu vào: [báo cáo Phase 1](report.md) và [Revision 1](revision-1.md). Trạng thái đầu vào: **PARTIAL**. Tài liệu này hướng dẫn triển khai; chưa sửa code, cài adapter hay gửi prompt ra ngoài.

## 1. Giữ phần đã chạy; sửa đúng các gap

Revision 1 đã có lệnh `forgerust agent run --backend codex|claude --prompt ...`, launcher không qua shell, luồng ACP stdio `initialize → session/new → session/prompt`, giới hạn frame/prompt, lọc update theo session và stream text trước response cuối với adapter giả. Không viết lại transport chỉ để đổi sang SDK nếu chưa có nhu cầu.

Ba gap cần đóng: `session/new` còn dùng cwd hiện tại dù không bind project; cleanup child trực tiếp chưa chứng minh cleanup descendants hay cancel ACP; chưa có profile an toàn và chạy thật cho từng backend. Báo cáo cũng chưa ghi full aggregate exit 0 sau source cuối. `cargo check` hoặc smoke giả không thay thế các gate này.

## 2. P0 — Thay cwd thật bằng môi trường chạy cô lập

Bắt đầu ở `src/cli/commands/agent.rs`. Trước khi thay đổi, tìm và đọc launcher, lifecycle và các test liên quan bằng `code_search` → `code_read` có checksum; lặp lại với source cuối theo quy tắc repo. Các mục dưới đây là yêu cầu cần kiểm chứng, không phải mô tả khả năng sẵn có.

1. Tạo workspace tạm riêng theo lần chạy, không chứa repo, `.git`, source hay config người dùng. Đặt cả cwd tiến trình con lẫn `session/new.cwd` vào workspace này. Không mount hay truyền project root, không khai báo MCP tools, không kế thừa project hooks/plugins. Dọn workspace sau khi đã thu hồi tiến trình.
2. **Không coi temp cwd hoặc `env_clear()` là sandbox.** Kiểm tra cơ chế chính thức theo phiên bản thực tế để vô hiệu hóa built-in file/shell, config người dùng, hooks, plugins và MCP; nếu không cưỡng chế được, cần runner cô lập không cấp quyền đọc/ghi project hoặc home thật và không thực thi lệnh do agent yêu cầu. Runner chỉ cấp đường mạng cần thiết cho profile direct đã duyệt, không mở gateway tùy ý. Nếu thiếu cơ chế cô lập, từ chối trước khi gửi prompt; không fallback sang chạy trong project thật.
3. Không tự duyệt permission request. Nếu backend yêu cầu capability có tác dụng ngoài phạm vi text-only, từ chối hoặc kết thúc lượt với lỗi rõ ràng. Dùng fixture vô hại kiểm tra cwd giả, không có MCP, marker ngoài vùng không truy cập được và yêu cầu permission bị từ chối. Chỉ claim mức cô lập đã được test, không suy từ fixture sang adapter thật.

## 3. P0 — Profile direct và xác thực riêng cho Codex/Claude

- Giữ `FORGERUST_CODEX_ACP` và `FORGERUST_CLAUDE_ACP` là cấu hình executable do operator kiểm soát, không lấy đường dẫn/cờ lệnh từ prompt, không tự tải adapter hay chạy installer. Kiểm chứng đường dẫn/version và runtime theo từng adapter; không dựa vào cwd để tìm launcher. Ghi version pin và tài liệu tham chiếu; báo cáo hiện chưa ghi version cụ thể của Claude adapter.
- Xác minh bằng tài liệu upstream đúng version cơ chế auth hỗ trợ và requirement về env/home. Revision 1 chỉ giữ `PATH`; không giả định đăng nhập dùng được trong môi trường đó. Truyền **chỉ** cấu hình cần thiết theo profile đã duyệt, dùng credential store cô lập nếu adapter hỗ trợ; không kế thừa toàn bộ env/home, không truyền key qua CLI, repo, prompt hay log. Không in stderr thô để diagnose auth. Phân biệt lỗi thiếu executable, thiếu auth, unsupported version và lỗi kết nối bằng thông tin an toàn.
- Chỉ dùng endpoint direct; không kế thừa endpoint override/proxy tùy ý, không thêm gateway hoặc model routing trong revision này. Dùng sentinel giả để kiểm tra leak qua argv, stdout/stderr, transcript và log. Nếu không thể dùng auth riêng mà vẫn giữ ranh giới an toàn, ghi backend `BLOCKED`; không bỏ guard để đạt smoke pass.

## 4. P0 — Hủy đúng hợp đồng, thu hồi tiến trình và giữ stream

- Xác minh `session/cancel` theo ACP version và backend đã chọn; không suy rằng vắng một field capability trong handshake nghĩa là cancel không tồn tại. Nếu phiên hỗ trợ, gửi cancel cho đúng session khi `Ctrl-C`, chờ trong thời hạn ngắn cho lượt prompt dừng, rồi cưỡng chế shutdown nếu cần. Không đòi acknowledgement riêng nếu phiên bản chỉ định cancel là notification; ghi rõ kết quả prompt sau cancel hay chỉ dùng cleanup fallback.
- Dùng nhóm tiến trình/runner supervision phù hợp với nền tảng để thu hồi cả cây tiến trình do ForgeRust sở hữu; không dùng PID pattern quét tiến trình ngoài phiên. Kill/reap adapter và dọn descendants trên success, EOF, lỗi protocol/output, timeout và hủy; giới hạn thời gian cleanup. Nếu không bảo đảm boundary trên nền tảng nào, ghi `UNSUPPORTED` thay vì báo cleanup pass.
- Giữ phân biệt completion hợp lệ, canceled, timeout và transport error. Không coi EOF sau một text chunk là success, không tự retry prompt. Flush text trước response cuối; test bằng handshake fixture có điểm đồng bộ, không khẳng định streaming chỉ vì thấy text sau khi process thoát. Giữ giới hạn frame/prompt; kiểm thử các frame sai, sai session/request ID và ký tự điều khiển terminal không đáng tin cậy.

## 5. P1 — Nghiệm thu sau source change cuối

1. Test giả qua CLI/stdio: stream trước completion; thiếu config/auth; timeout/EOF; Ctrl-C khi cancel được xử lý và khi adapter không phản hồi; adapter giả sinh child để xác minh cleanup ngay cả ở nhánh lỗi. Không cần key thật. Kiểm tra không còn tiến trình test hoặc thư mục tạm sau khi thoát.
2. Chỉ sau khi operator cấu hình adapter/auth, duyệt dữ liệu mẫu và chi phí, chạy CLI thật riêng cho **Codex direct** và **Claude Code direct** trong workspace cô lập. Mỗi backend cần một lượt hoàn tất và một lượt hủy khi còn chạy; ghi version, text đến khi lượt còn mở, kết quả cuối, cancel hoặc fallback, exit code và cleanup. Không truyền source, diff hoặc secret. Chưa có điều kiện thì ghi `BLOCKED` kèm lý do, không thay bằng mock.
3. Chạy `cargo fmt --all --check`, `cargo check --all-targets`, `git diff --check`, `cargo test --lib agent -- --test-threads=1`, integration test ACP thực có trong repo và `cargo test --all-targets --no-fail-fast -- --test-threads=1`. Dùng schema disposable nếu suite cần DB; ghi exit code, passed/failed/ignored và cleanup. Nếu incremental `SIGBUS` lặp lại, ghi lần fail riêng, rồi chạy lại với `CARGO_INCREMENTAL=0`; không tính lần SIGBUS là PASS.
4. Append Revision 2 vào `report.md`: tách **mock**, **live theo backend**, **full local regression** và **remote CI** (nếu có, ghi đúng SHA/run). Không ghi key, raw transcript, absolute secret path hay stderr chưa lọc.

**Definition of Done:** hai backend direct đều được kiểm chứng live trong profile cô lập, có evidence stream, cancel/fallback và cleanup; full regression sau thay đổi cuối exit 0. Nếu thiếu bất kỳ gate nào, giữ Phase 1 **PARTIAL**. Không mở MCP, project binding, terminal tool renderer, gateway, resume hay edit overlay trong Revision 2.
