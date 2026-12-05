# Revision 41 Git — R10
## Hướng dẫn đóng gói commit và nghiệm thu remote sau `revision-41-git-r9-rp.md`

> Ngày: 2026-12-03
>
> Phạm vi: tạo một commit SHA reproducible chứa Git R1–R8 implementation/test artifacts, sau đó chạy remote CI đúng exact SHA.

## 1. Kết luận R9

R9 đã xác nhận local evidence:

```text
Git metadata fault injection: PASS local
Git metadata integrity: PASS local
R1–R8 local regression: PASS
full local validation: PASS
```

R9 cũng xác nhận Git R1–R9 implementation/report scope đã được commit và push:

```text
HEAD: b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
branch: ci/phase3-search-validation
remote branch SHA: b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
Git R1–R9 scope: committed and pushed
remote CI exact SHA: NOT RUN
release acceptance: PARTIAL
```

Vì vậy R10 **không cần code production mới và không cần tạo commit/push mới** theo evidence hiện tại. Công việc chính là chạy remote CI trên đúng exact SHA `b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c`, hoặc ghi rõ blocker nếu workflow không thể chạy.

## 2. Quy tắc trước khi chạy remote CI

R9 đã ghi nhận commit và push hoàn tất, nên không lặp lại commit/push chỉ để chạy validation. Trước khi chạy workflow:

```text
xác nhận exact SHA b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c;
xác nhận remote branch đang trỏ đúng SHA;
xác nhận workflow sẽ checkout đúng SHA, không chỉ branch tip;
xác nhận database/migration fixture của CI;
xác nhận secrets chỉ dùng qua CI secret manager;
không in credential hoặc raw environment;
```

Nếu SHA hoặc branch đã thay đổi sau R9, phải tạo report mới cho SHA mới và chạy lại local validation; không dùng evidence cũ.

## 3. Phạm vi commit (không mở lại nếu SHA không đổi)

SHA đã được commit/push theo R9. Không stage hoặc commit lại các file chỉ để tạo thêm SHA. Chỉ mở lại phạm vi commit nếu audit phát hiện SHA `b1d042c` thiếu implementation thực tế hoặc remote branch không trỏ đúng SHA.

Nếu buộc phải tạo commit sửa lỗi, phải:

```text
xin authorization trước commit/push;
chạy lại local validation;
tạo report exact SHA mới;
không dùng report R9 làm evidence cho SHA mới.
```

Các file Git R1–R8 đã được R9 xác nhận trong commit; danh sách dưới đây chỉ dùng cho audit, không phải lệnh stage:


```text
migrations/20261203000100_create_project_git_integrations.up.sql
migrations/20261203000100_create_project_git_integrations.down.sql
src/cli/command.rs
src/cli/dispatcher.rs
src/cli/commands/git.rs
src/modules/git/mod.rs
src/modules/git/model.rs
src/modules/git/error.rs
src/modules/git/repository.rs
src/modules/git/service.rs
tests/git_service.rs
tests/git_metadata.rs
tests/git_persistence_failure.rs
```

Chỉ stage file thực sự tồn tại và thuộc implementation. Có thể stage các report Git R1–R10 nếu product muốn lưu documentation cùng commit, nhưng phải xác định rõ report nào là deliverable của commit.

Không stage tự động:

```text
docs/search-code/phase-4/revision-1..39 cũ đã bị xóa;
search Phase 4 unrelated changes;
BeautifulRust temporary files;
`.forgerust/tmp/BeautifulRust`;
local config/credential files;
`.env`, token, key hoặc generated output.
```

Nếu implementation Git nằm trong uncommitted changes lẫn với thay đổi unrelated trong cùng file, phải tách patch cẩn thận hoặc dừng để tránh commit nhầm. Không dùng destructive reset để dọn working tree.

## 4. Validation trên exact SHA

Vì R9 đã commit/push, validation R10 phải chạy trên đúng commit:

```text
b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
```

Remote workflow cần thực hiện tương đương:

```bash
cargo fmt --check
cargo check --all-targets
cargo test --lib cli::command::tests --no-fail-fast -- --test-threads=1
cargo test --test git_service --no-fail-fast -- --test-threads=1
cargo test --test git_metadata --no-fail-fast -- --test-threads=1
cargo test --test git_persistence_failure --no-fail-fast -- --test-threads=1
cargo test --all-targets --no-fail-fast -- --test-threads=1
```

Ghi riêng:

```text
passed
failed
ignored
blocked
pre-existing warnings
workflow/run ID
runner/environment
exact SHA checked out
```

Không dùng branch name hoặc SHA cha để claim exact-SHA evidence.

## 5. Commit contract — đã hoàn tất theo R9

R9 đã xác nhận commit/push thành công tại SHA:

```text
b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
```

Không tạo commit mới trong R10 chỉ để lặp lại packaging. Chỉ khi audit phát hiện SHA thiếu implementation hoặc có bug thực tế mới mở lại commit/push theo authorization riêng.

## 6. Remote CI

Push đã hoàn tất theo R9. R10 chỉ chạy hoặc theo dõi remote CI trên exact SHA:

```text
exact commit SHA: b1d042cdc5534e6f5ce20ce9e41250a7d6c0a79c
remote branch: ci/phase3-search-validation
workflow checkout: exact SHA, không chỉ branch tip
```

Không push lại nếu SHA không thay đổi. Nếu cần trigger workflow bằng thao tác external mới, phải có authorization riêng.

Remote CI report phải có:

```text
workflow/run ID
exact SHA
runner/environment
migration/database setup
Git test results
full all-targets result
ignored/blocked tests
warnings
```

Không log credential, token hoặc raw environment. Không tự cài system Git hoặc dùng sudo.

Nếu remote branch protection yêu cầu pull request, tạo PR chỉ khi user yêu cầu; PR body phải kết thúc bằng:

```text
🤖 Generated with [Claude Code](https://claude.com/claude-code)
```

## 7. Acceptance matrix

### Local

```text
Git metadata fault injection: PASS local
Git metadata integrity: PASS local
R1–R8 regression: PASS local
```

### Commit

```text
Git R1–R8 implementation artifacts: present in exact commit SHA
no unrelated files staged
no secrets staged
```

### Remote

Chỉ khi CI đúng SHA pass:

```text
remote exact-SHA validation: PASS
```

Nếu chưa push/chưa chạy:

```text
remote exact-SHA validation: NOT RUN
release acceptance: PARTIAL
```

Nếu CI fail:

```text
remote exact-SHA validation: FAIL
release acceptance: BLOCKED hoặc PARTIAL tùy failure
```

## 8. Không cần code mới nếu audit đạt

Không cần production code mới nếu:

```text
R8 fault-injection implementation đã đúng;
R8 tests đã pass;
R9 chỉ thiếu exact-SHA packaging/remote evidence;
working tree audit không phát hiện regression.
```

Chỉ sửa code nếu audit hoặc CI exact SHA phát hiện bug thực tế. Không tạo code speculative cho commit/push/authentication trong R10.

## 9. Deliverable

Sau khi hoàn tất commit/CI hoặc ghi blocker, tạo:

```text
docs/search-code/phase-4/revision-41-git-r10-rp.md
```

Report phải ghi:

```text
exact commit SHA
files included/excluded
pre-commit validation
commit result
push result hoặc NOT RUN
remote workflow/run ID hoặc NOT RUN
remote test results
ignored/blocked classification
local/remote/release status
known limitations
final PASS/PARTIAL/BLOCKED
```

Không sửa `revision-41-git-r9-rp.md`; R9 giữ nguyên historical evidence.
