# code_grep

Grep bounded trong project root.

## Tham số chính

- pattern hoặc patterns: mẫu tìm kiếm.
- mode: matches, files_with_matches, files_without_match, count, count_matches hoặc files.
- path/paths, glob/iglob: bộ lọc project-relative.
- case_mode, fixed_strings, word, line_regexp, multiline.
- limit, max_per_file, context và sort tùy chọn theo schema.

Không truyền root, project_id, command hoặc absolute path. Nếu invalid_pattern, invalid_glob hoặc denied_path, sửa đúng field tương ứng rồi gọi lại.
