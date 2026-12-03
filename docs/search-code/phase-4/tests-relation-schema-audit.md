# Tests Relation Schema Audit

Ngày: 2026-12-02

| Contract | Evidence | Status | Ghi chú |
|---|---|---|---|
| Test file identity | `code_index_tests.test_file_id` FK → `code_index_files.id` | Verified | Đây là file chứa test |
| Source file identity | `code_index_tests.source_file_id` FK → `code_index_files.id` | Verified | Đây là file source được test |
| Direction | `test_file_id -> source_file_id` từ migration + `resolve_test_source` | Verified | Không suy ra từ tên file |
| Project scope | `project_id` trực tiếp + hai FK file | Verified | Query phải bind project |
| Publication/current | Không có `resolution_status`, `is_broken`, `index_version`, `graph_version` trên tests table | Not verified | Không thể dùng graph publication guard hiện tại |
| Checksum evidence | Không có source/test checksum trên tests table | Not verified | Không map current/stale an toàn |
| SearchRepository mapping | `fetch_related` chỉ hỗ trợ imports/dependencies/calls/references | Verified | Tests chưa được expose |
| RelatedResult direction | Chưa có contract response cho test relation | Not verified | Không thêm vào default API |

## Decision

Tests relation giữ `DEFERRED`. Migration xác minh được hướng `test_file_id -> source_file_id` và project scope, nhưng thiếu publication/version/checksum semantics và RelatedResult mapping. Không tạo mock resolved row hoặc ép relation thành PASS.
