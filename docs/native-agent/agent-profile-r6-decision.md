# Agent profile R6 — Decision record về project binding

# Agent profile R6 — Project binding decision record

Ngày: 2026-12-15

## Quyết định hiện tại / Current decision

Agent profile vẫn là **global static profile metadata**. R6 không thêm `project_id` vào bảng `agents`, không tạo runtime execution columns và không mở native tool execution.

Project binding sẽ là một domain server-owned riêng hoặc được resolve từ authenticated server context đã được authorize. Client không được gửi project tùy ý trong body, query hoặc header để mở quyền FileService/MCP.

## Contract đã triển khai / Implemented contract

File `src/modules/agent_profiles/binding.rs` định nghĩa:

- binding bất biến gồm profile/version, actor, project, binding version, enabled và checksum;
- immutable invocation snapshot chỉ chứa identity/reference, protocol cố định `anthropic-messages`;
- fail-closed cho missing, disabled, invalid, actor mismatch, project mismatch, profile/version mismatch và checksum mismatch;
- checksum canonical không chứa secret, prompt, transcript hoặc tool payload.

Contract hiện chưa được nối vào database/router vì owner chưa chốt nguồn binding production.

## Owner decisions còn thiếu / Required owner decisions

1. Profile global hay project-scoped.
2. Một profile có được dùng cho nhiều project không.
3. Binding do Admin hay project owner quản lý.
4. Route nào cung cấp project context đã authorize cho `/invoke`.
5. Revoke/update semantics khi invocation đang chạy.
6. Acceptance packet có bind project/binding version hay không.
7. Nguồn kiểm tra actor membership/RBAC.
8. Cleanup khi project bị xóa hoặc binding bị revoke.

Cho tới khi các quyết định này được xác nhận, mọi native tool invocation phải giữ fail-closed hoặc text-only compatibility được ghi rõ; không fallback text-only để che lỗi binding tool-capable.
