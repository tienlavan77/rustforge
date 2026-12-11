# `rust_check` — Revision 1: Kiểm tra bản Rust đang staged

> Trạng thái: kế hoạch, chưa triển khai. Không phụ thuộc ACP hay terminal renderer Phase 5.

## 1. Mục tiêu

Cho agent kiểm tra lỗi biên dịch Rust qua MCP trước khi `edit_commit`. Tool phải ghi rõ đã kiểm tra **bản disk** hay **snapshot có overlay**. `cargo check` chạy trên project root không chứng minh bản đang staged biên dịch được.

```text
edit_begin → edit_file / write_file / apply_patch → rust_check
           → edit_diff → người dùng duyệt → edit_commit
```

Revision này chỉ làm `cargo check`. Không thêm `rust_test`, Clippy, formatter, shell tùy ý hoặc tự động commit.

## 2. Contract đề xuất

- Tool mặc định **tắt**; chỉ bật cho project đã được cấu hình cho phép chạy build, qua MCP stdio gắn với project. Không công khai qua HTTP hay phiên global. Việc được phép đọc/sửa file không tự cấp quyền chạy build.
- MVP chỉ nhận `source: "staged" | "disk"`, mặc định `staged`. Với `staged`, nếu không có workspace hợp lệ thì trả `workspace_required`, không tự chuyển sang disk. `disk` là lựa chọn tường minh và vẫn chạy trên bản sao cô lập.
- Không nhận root, `project_id`, workspace ID, đường dẫn manifest, biến môi trường, executable, Cargo flags hoặc shell command từ caller. Chạy một profile cố định cho các target mặc định của workspace Cargo được hỗ trợ; không ghi nhãn `all-targets` nếu không chạy ở chế độ đó.
- Phản hồi có `status`, `source`, thông tin revision đã kiểm tra (snapshot ID và generation nếu staged), thời gian chạy, `truncated` và danh sách diagnostic có giới hạn: `severity`, `code`, `message`, path tương đối, dòng/cột nếu có.
- Phân biệt `passed`, `check_failed`, `timed_out` và lỗi hạ tầng/chính sách (`runner_unavailable`, `dependency_unavailable`, `unsupported_workspace`, `snapshot_conflict`, v.v.). Chỉ báo `passed` khi Cargo hoàn tất thành công. Nếu overlay đổi trong lúc chạy, báo kết quả dành cho snapshot cũ; không dùng như bằng chứng cho generation mới.

## 3. P0 — Snapshot và môi trường thực thi

1. Qua `FileService`, lấy project từ session đáng tin cậy; giữ read guard trong lúc chụp disk, kiểm tra journal recovery và capture overlay cùng generation một cách nhất quán. Hợp nhất `Modified`/`Created` vào snapshot, bỏ file `Deleted`, kiểm tra base checksum trước khi áp overlay. Nếu không thiết lập được snapshot nhất quán, báo conflict thay vì kiểm tra dữ liệu trộn. Cooperative guard không khóa writer bên ngoài ForgeRust: phát hiện revision disk thay đổi khi chụp và fail closed khi không xác nhận được.
2. Dựng snapshot riêng với giới hạn số file, bytes và độ sâu; giữ root confinement, no-follow và denylist. Không copy secrets, Git metadata, build artifacts hay journal. Manifest, lockfile, workspace members và path dependencies phải nằm trong phạm vi snapshot hỗ trợ; trường hợp không dựng đủ thì từ chối, không lén đọc project root hoặc đường dẫn bên ngoài.
3. **Thư mục tạm không phải sandbox.** `cargo check` có thể chạy build scripts và proc macros. Chỉ chạy qua runner cô lập có filesystem allowlist, source chỉ đọc, vùng build writable riêng, không mount host project hay secrets, không mạng, không kế thừa env nhạy cảm, giới hạn tài nguyên và kill cả cây tiến trình khi hết giờ/hủy. Dùng toolchain đã được cấu hình, không tự tải toolchain/dependency; chạy offline và locked với dependency đã chuẩn bị. Nếu runner hoặc isolation không khả dụng, từ chối chạy; không fallback sang Cargo trên host.
4. Giới hạn đồng thời, runtime và stdout/stderr. Parse Cargo JSON diagnostics; không trả raw stdout/stderr, snippet, path tuyệt đối hay thông tin nhạy cảm vào log. Chỉ đưa diagnostic đã lọc về MCP. Dọn snapshot và build artifacts cả khi thành công, lỗi, timeout hoặc hủy. Không cập nhật overlay, source disk, `CodeCache`, index, queue hay publication.

## 4. P1 — Tích hợp MCP

- Tách phần dựng snapshot, runner và parse diagnostic khỏi MCP handler. Thêm schema/capability riêng và kiểm tra quyền ở cả `tools/list` lẫn `tools/call`; không dùng lại quyền `file_read` hoặc `EditWorkspace` để cho phép thực thi.
- Giữ JSON đầy đủ trong giới hạn server. Hiển thị compact/expand là phần của client và không phải điều kiện để làm tool này. Không đưa ACP vào phạm vi Revision 1.

## 5. Kiểm thử và điều kiện nghiệm thu

- Fixture Rust nhỏ, dependencies đã chuẩn bị: disk hợp lệ nhưng staged có lỗi; rồi sửa lỗi chỉ trong overlay để `rust_check` pass mà disk chưa đổi. Kiểm tra cả file tạo/xóa staged, từ chối khi workspace không có hoặc journal cần recovery, và xác nhận không đọc nhầm disk khi staged bị lỗi.
- Kiểm tra project scope, global/HTTP denied, mặc định tắt và request có tham số ngoài schema. Kiểm tra confining runner bằng fixture vô hại: không đọc được marker ngoài vùng cho phép, không ghi vào snapshot hay project, timeout/hủy không để lại process hoặc thư mục tạm. Khi runner không khả dụng, phải trả lỗi và không chạy Cargo trên host.
- Kiểm tra parse diagnostic, path tương đối, giới hạn output và kết quả cũ khi generation thay đổi. Dùng MCP stdio thật cho ít nhất hai ca compile pass/fail; mock runner chỉ chứng minh wiring, không chứng minh isolation.
- Chạy format/check, targeted tests và full serial `cargo test --all-targets --no-fail-fast -- --test-threads=1` sau thay đổi cuối, với disposable DB nếu suite yêu cầu. Ghi rõ exit code, pass/fail/ignored và cleanup. Không gọi tool đã nghiệm thu nếu mới có mock, thiếu isolation evidence hoặc full regression chưa pass.
