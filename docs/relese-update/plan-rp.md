# Báo cáo triển khai release/update — 2026-12-21

## Revision 1 — phiên bản đầu 1.0.0

Trước revision này chưa có `plan-rp.md`, nên không có lịch sử nghiệm thu để kế thừa.
Trạng thái: **PARTIAL — source đã triển khai, chưa nghiệm thu production distribution**.

### Đã triển khai

- Installer Rust độc lập trong `installer/`, profile release tối ưu kích thước. Bản đo có
  nhúng public key fixture khoảng 2,6 MB; đây là artifact thử nghiệm, không phải release thật.
  Không yêu cầu Python/Cargo trên máy người dùng; cần OpenSSL 3 và MariaDB có sẵn.
- Đặt version root và installer thành **1.0.0**. CLI có `setup`, `release`, `update`,
  `rollback`, `--project-root`; release dự kiến dùng tag `v1.0.0`.
- Wizard cấu hình database/server, provisioning tùy chọn trong một schema, Admin đầu tiên
  dùng Argon2id, password che `*`. Bootstrap giữ advisory lock MariaDB và transaction
  user/role; không reset password, không promote user cũ. JWT secret sinh từ OS randomness.
- `.env` tại project root, tạo nguyên tử quyền `0600`, không ghi đè khi chạy lại. Resolver
  bỏ fallback user-global; lifecycle và CLI dùng cùng host/port của dự án.
- Chữ ký Ed25519 qua OpenSSL, manifest xác thực trước parse/chạy binary, size/checksum,
  tên artifact cố định, staging, installation lock, current symlink nguyên tử và journal.
- Update lưu previous version, migrate/verify/start/health, tự phục hồi bản cũ khi lỗi;
  recovery chỉ chọn executable đã xác thực đúng old/next trong journal.
- Policy update ban đầu đòi migration fingerprint giống nhau. Khác schema bị chặn trước
  dừng server; không tự down migration. Worker/MCP đang chạy và server dự án khác dùng chung
  store bị từ chối, chưa tự drain toàn bộ các process này.
- Workflow GitHub Actions build/test/sign/publish; private key lấy từ Actions secret,
  public key nhúng lúc compile. Script Python chỉ chạy packaging trên CI.
- Hướng dẫn vận hành: [README.md](README.md).

### Evidence local

| Kiểm tra | Kết quả | Evidence |
|---|---|---|
| Distribution/config/bootstrap ban đầu | 5 PASS, 0 FAIL, 0 ignored | `/tmp/forgerust-distribution-acceptance.log`; gồm bootstrap MariaDB disposable chạy `--include-ignored` |
| Resolver control-plane config | 9 PASS, 0 FAIL, 0 ignored | `/tmp/forgerust-distribution-config.log` |
| Installer Rust, sau bổ sung command contract | 4 PASS, 0 FAIL, 0 ignored | `/tmp/forgerust-rust-installer-final.log` |
| Lifecycle log qua restart | 1 PASS, 0 FAIL, 0 ignored | `/tmp/forgerust-distribution-lifecycle.log`, `server_logs_survive_restart` |
| Packaging fixture | PASS | Đúng năm artifact, manifest/signature verify bằng fixture key; không publish |

Kiểm thử chữ ký dùng key tạm, không tạo key phát hành production. Test database dùng schema
disposable; không bootstrap Admin trong database dự án đang vận hành. Bản installer build với
fixture key không được dùng phát hành thật.

### Phần chưa nghiệm thu / giới hạn

- Chưa có full two-version update/rollback qua HTTP download + server/database thật trong
  cùng flow; chưa đủ fault injection disk full, crash từng phase, start lỗi và concurrent updater.
- Chưa thử cài trên máy sạch, đăng nhập Admin sau cài và rollout prerelease.
- Chưa cấu hình/kiểm chứng signing key production, environment protection và Remote CI.
- Key rotation chưa có. Artifact installer đầu tiên được tin cậy qua nguồn tải GitHub HTTPS;
  manifest ký xác thực CLI/server tải tiếp.
- Database hiện hữu còn hai historical account migrations chưa apply bị setup từ chối để
  tránh các migration cũ thay user/password. Không sửa checksum migration đã phát hành.
- Managed host chỉ nhận localhost, loopback hoặc wildcard. Provisioning chưa có wizard
  tùy chỉnh CA/client certificate cho database TLS; không coi kết nối remote TLS đã nghiệm thu.
- `code_search` tìm được source; `code_read` lỗi `workspace_inactive`/`invalid_request` trong
  phiên này. Đã dùng đọc trực tiếp đúng file làm fallback, không coi code_read đã thành công.
- Chưa chạy full regression toàn dự án cho thay đổi này. Warning Cargo hiện hữu vẫn còn.

Chưa tạo/push tag, publish release, cài đè binary hệ thống hoặc restart server production.
Các gate local không thay thế nghiệm thu production; chưa đánh dấu toàn bộ kế hoạch COMPLETED.

## Revision 1.1 — kiểm tra cuối source Rust

Kế thừa Revision 1: PARTIAL, đã có installer/setup/distribution và các targeted PASS;
chưa có two-version rollout, máy sạch hoặc Remote CI. Không thay đổi các giới hạn đó.

- Chạy lại `cargo test --lib distribution -- --include-ignored --test-threads=1` sau khi
  siết recovery journal và thêm managed-host preflight: **6 PASS, 0 FAIL, 0 ignored**,
  `/tmp/forgerust-distribution-acceptance-final.log`. Có bootstrap MariaDB disposable.
- `cargo check --all-targets`: PASS, `/tmp/forgerust-distribution-final-check.log`.
- `cargo fmt --all --check`, formatter installer và `git diff --check`: PASS.
- Installer `cargo build --release --locked --manifest-path installer/Cargo.toml` có nhúng
  public key fixture: PASS; smoke `--help`: PASS; kích thước **2.670.040 byte**.
  Evidence `/tmp/forgerust-installer-final-release-build.log`. Private fixture key được xóa
  khi kết thúc script, artifact này vẫn chỉ dùng thử nghiệm.
- Kiểm tra CLI debug đã báo `forgerust 1.0.0` và có `update --help` đúng contract.
- Build cuối `cargo build --bin forgerust --bin forgerust-server`: **PASS**, log
  `/tmp/forgerust-distribution-final-build.log`. CLI và server đều báo version `1.0.0`;
  smoke `setup --help` và `distribution-schema`: PASS. Không cài đè binary đang dùng.

Trạng thái nghiệm thu vẫn **PARTIAL**. Chưa phát hành `v1.0.0`.

## Revision 1.2 — release tự commit và push source

Kế thừa Revision 1.1: local distribution/installer đã PASS, toàn bộ nghiệm thu vẫn PARTIAL
vì thiếu two-version production rollout/Remote CI. Bổ sung này không đóng các gap đó.

- `release` yêu cầu Git root và named branch; chọn các path source/distribution được cho phép,
  tự stage/commit với message `Release ForgeRust <version>` khi có thay đổi.
- Push branch hiện tại và tag bằng `git push --atomic`; không force hoặc ghi đè tag.
  Push lỗi giữ commit/tag local và báo hướng xử lý.
- Dry-run liệt kê selected/excluded path, không stage/commit/tag/push. Staged path ngoài
  phạm vi bị từ chối, không âm thầm unstage dữ liệu của người dùng.
- Loại path `.env` (trừ template), private key `.pem`/`.key`, runtime `.forgerust/`, target,
  fixture ngoài phạm vi. Bộ lọc không phát hiện mọi secret vô tình viết trong source;
  maintainer vẫn cần review nội dung trước release.
- Targeted test `distribution_release_source_scope`: **1 PASS, 0 FAIL, 0 ignored**,
  `/tmp/forgerust-release-auto-commit-test.log`. Chưa thử push lên GitHub thật.
- README và plan đã cập nhật hành vi commit/push mới. Không chạy phát hành thật trong phiên này.
- Kiểm tra dry-run phát hiện parser TOML cũ không đọc inline table nhiều dòng trong Cargo.toml;
  đã đổi sang `cargo metadata --offline --no-deps`. Remote SSH alias được kiểm tra bằng
  `ssh -G` để xác nhận hostname GitHub/user git thay vì từ chối alias hợp lệ.
- Validation cuối: test scope **1 PASS, 0 FAIL, 0 ignored**
  (`/tmp/forgerust-release-auto-final-test.log`), build CLI **PASS**
  (`/tmp/forgerust-release-auto-final-build.log`), dry-run thực tế **PASS**, dự kiến commit
  33 source paths trên branch `ci/phase3-search-validation`
  (`/tmp/forgerust-release-auto-final-dry-run.log`). Không stage/commit/push/tag thật.
- `cargo check --all-targets` trước hai sửa preflight cuối: PASS
  (`/tmp/forgerust-release-auto-check.log`); source cuối đã được compile bởi targeted test/build.
  Formatter và diff check PASS. Chưa có full regression hoặc GitHub push integration cho nhánh mới.
