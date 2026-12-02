# Báo cáo R1 — Kiểm tra và bổ sung Phase 1 Code Search

Ngày: 2026-12-01
Kết quả: FOUNDATION PASS / PHASE 1 PARTIAL

## Đã sửa

- Chuẩn hóa alias tiếng Việt theo cụm từ longest-match: đăng ký, đăng nhập, người dùng, mật khẩu, vai trò.
- Sửa matched_fields để phản ánh đúng field thật: path, language, file summary, symbol key/name/kind/summary/signature.
- Thêm database integration test production-path tại `tests/search_code.rs`.
- Test đi qua parser registry, transactional index repository, MariaDB thật và CodeSearchTool.
- Test cross-project isolation, language/path/kind filter, ranking, checksum và current status.

## Evidence integration

Test `search_is_project_scoped_and_evidence_backed` PASS với:

- query `đăng ký user`;
- indexed Rust source thật;
- filter `language=rust`, `path=src/auth`, `kind=method`;
- symbol `AuthService::register`;
- checksum thật từ Code Index;
- status `current`;
- project B không leak vào project A.

## Validation

```text
cargo fmt --check: PASS
cargo check --all-targets: PASS
cargo test --test search_code: PASS
cargo test --lib tools::code_search::tests: PASS
cargo test --all-targets --no-fail-fast: PASS
38 unit tests: PASS
0 failed
```

## Các giới hạn còn lại

- SQL search vẫn nằm trong `modules/tools/code_search.rs`, chưa tách `search_repository.rs`.
- Chưa có HTTP search endpoint; HTTP deferred.
- Stale checksum mutation fixture riêng chưa hoàn tất.
- `Unsupported` status chưa có production path rõ ràng.
- `code_index_metadata` publication semantics cần được tài liệu hóa sâu hơn.
- Chưa có CLI integration smoke riêng cho JSON output.

## Trạng thái

Phase 1 Search hiện đạt foundation và database integration acceptance. Chưa gọi production release hoàn chỉnh vì HTTP adapter, stale mutation fixture và repository boundary còn pending.
