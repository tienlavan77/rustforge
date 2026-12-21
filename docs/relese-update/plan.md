# Kế hoạch production release, installer, update và rollback

Ngày: 2026-12-21. Trạng thái: **PLAN — chưa triển khai**.

## Mục tiêu và quyết định đã chốt

Bản production đầu tiên: **1.0.0**, tag **v1.0.0**.

- Phát hành bộ CLI và server trên GitHub Releases.
- Người dùng lần đầu tải một installer nhỏ, không cần cài Rust/Cargo.
- Những lần sau dùng `forgerust update` để nâng version và restart server đang chạy.
- `forgerust release` dành cho maintainer phát hành; `forgerust rollback` quay về bản cài cũ.
- **Cấu hình `.env` nằm tại thư mục dự án**, không dùng `~/.config/forgerust/.env` làm vị trí mặc định cho thiết kế này.
- Update/rollback giữ nguyên `.env`, source project, database, session, message và timeline.
- Phạm vi ban đầu: Linux x86_64. ARM64 hoặc hệ điều hành khác chỉ công bố hỗ trợ sau build/test tương ứng.
- Installer có wizard thiết lập database và Admin đầu tiên; tự chạy migration, tạo Admin thành công rồi mới khởi động HTTP server.

## Hiện trạng

- Package hiện có CLI `forgerust` và server `forgerust-server`, version trong `Cargo.toml`.
- Có `install-bin`, quản lý server start/stop/restart, kiểm tra PID và listener.
- Chưa có distribution manifest, installer nhỏ, updater hoặc workflow GitHub Release.
- Lifecycle server hiện phụ thuộc working directory và PID file theo thư mục; cần chuẩn hóa trước khi update từ mọi nơi.
- Startup kiểm tra migration bằng `verify_migrations()`. Phải thiết kế compatibility cho rollback để tránh `schema_incompatible`.
- Cơ chế cấu hình hiện có dùng cấu hình user-global; cần chuyển production path về `.env` của dự án theo quyết định mới, đồng thời xử lý tương thích rõ ràng.

## 1. Contract CLI

| Lệnh | Hành vi |
|---|---|
| `forgerust release 1.1.0` | Kiểm tra version/source, commit source hợp lệ, push branch/tag và kích hoạt workflow build/phát hành |
| `forgerust release 1.1.0 --dry-run` | Chỉ kiểm tra điều kiện phát hành, không tạo tag hoặc publish |
| `forgerust update` | Tìm stable release mới, tải, xác minh, cài và restart server đang chạy |
| `forgerust update --check` | Chỉ hiển thị version hiện tại và version mới |
| `forgerust update --version 1.1.0` | Cài release cụ thể |
| `forgerust rollback` | Chuyển về bản cài thành công trước đó và restart server nếu đang chạy |
| `forgerust rollback --version 1.0.0` | Chọn bản cũ cụ thể đã cài |

`release` cần quyền maintainer trên GitHub; `update` release public không cần token GitHub.
Các lệnh update/rollback cần nhận cùng ngữ cảnh dự án/server; đề xuất `--project-root <path>` khi chạy ngoài dự án.
Không tự chọn một server khác hoặc suy đoán dự án từ process không được quản lý.

## 2. Layout binary và cấu hình dự án

```text
~/.local/bin/
  forgerust                         # launcher nhỏ, ổn định

~/.local/share/forgerust/
  releases/
    1.0.0/
      forgerust
      forgerust-server
      manifest.json
    1.1.0/
      forgerust
      forgerust-server
      manifest.json
  current -> releases/1.1.0
  install-state.json                # current, previous và project_root

<project-root>/
  .env                              # cấu hình runtime của dự án
  .forgerust/
    messages/
    log/
    tmp/
```

- CLI/server chuyển version cùng nhau qua thay `current` nguyên tử.
- `.env` không nằm trong archive release và không chứa cấu hình của máy maintainer.
- Lưu project root/config path tuyệt đối trong metadata server được quản lý để restart giữ đúng cấu hình, dù CLI chạy từ thư mục khác.
- Startup, migrate, update preflight và restart phải dùng cùng resolver `.env` dự án; không âm thầm fallback sang `.env` dự án khác hoặc file user-global.
- Installer chỉ tạo `.env` từ template khi chưa có, không ghi đè file đã tồn tại; kiểm soát quyền đọc file chứa secret.
- Hướng dẫn chuyển cấu hình user-global cũ sang dự án phải tường minh, giữ bản cũ và tránh in secret ra log.
- Binary hiện dùng chung theo user. Nếu nhiều server/dự án dùng cùng installation, update phải kiểm kê và xử lý toàn bộ process liên quan hoặc từ chối phạm vi mơ hồ; không để mixed version ngoài kiểm soát.

## 3. Installer lần đầu

Installer là binary Rust nhỏ độc lập (`installer/`), không yêu cầu Python hay Cargo trên máy người dùng.
OpenSSL dùng xác minh chữ ký bằng implementation đã có.

Người dùng tải `forgerust-installer-linux-x86_64` rồi chạy trong thư mục dự án hoặc chỉ định root.

1. Nhận diện hệ điều hành/kiến trúc và kiểm tra target được hỗ trợ.
2. Resolve project root và `.env` của dự án.
3. Tìm stable release tương ứng; tải manifest, chữ ký và hai binary vào staging.
4. Xác minh chữ ký manifest bằng trust key đi kèm installer, kiểm tra checksum/kích thước artifact.
5. Kiểm tra size/checksum và đúng hai tên binary được cho phép; không giải nén archive.
6. Cài launcher, CLI/server và metadata installation.
7. Chạy wizard hỏi cấu hình database/server và tài khoản Admin đầu tiên theo mục 3.1.
8. Kiểm tra kết nối, thiết lập database theo chế độ người dùng chọn và lưu `.env` dự án nguyên tử với quyền `0600`.
9. Dùng binary release đã xác minh để tự chạy migration trong đúng database đã chọn.
10. Tạo tài khoản Admin đầu tiên qua service dùng chung, hash password và gán role trong transaction; không mở HTTP route bootstrap công khai.
11. Kiểm tra schema và trạng thái bootstrap; chỉ khởi động server khi migration và Admin đều hoàn tất.
12. Kiểm tra health/version rồi hiển thị địa chỉ server và username Admin, không hiển thị password hay credential database.

### 3.1. Thông tin wizard cần hỏi

| Nhóm | Thông tin |
|---|---|
| Dự án/server | Thư mục dự án, địa chỉ bind, port HTTP |
| MariaDB | Host, port, tên database, username và password kết nối; TLS khi kết nối từ xa |
| Chế độ database | Dùng database/user đã có hoặc tạo database/user ứng dụng mới khi có quyền provisioning |
| Quyền provisioning (nếu tạo mới) | Username/password database operator được phép tạo database và cấp quyền trong phạm vi đã chọn |
| Admin ứng dụng đầu tiên | Username, email, password và nhập lại password |

Wizard hỏi địa chỉ server với giá trị mặc định đã chốt:

```text
Server host [127.0.0.1]:
Server port [3300]:
```

Nhấn Enter dùng mặc định; cho phép nhập host/port khác. Kiểm tra port là số nguyên trong
phạm vi 1–65535 và kiểm tra bind được trên địa chỉ đã chọn trước khi lưu cấu hình và start.
Nếu port bị chiếm hoặc không có quyền bind, báo rõ để người dùng chọn lại; không tự kill
process đang chiếm port hoặc tự chuyển port. Server vẫn phải xử lý lỗi bind nếu port bị
process khác chiếm giữa bước kiểm tra và lúc start. Lưu host/port theo tên biến cấu hình
runtime hiện có trong `.env` tại project root; restart/update dùng lại đúng giá trị này.

Password database và password Admin là hai credential khác nhau. Trường password hỗ trợ paste,
hiển thị `*`, không đưa vào command-line arguments, log, journal hay telemetry. Wizard giải thích
phạm vi thao tác trước khi tạo database/user. MariaDB phải có sẵn; cài MariaDB ở cấp hệ điều hành
không thuộc wizard ban đầu này.

### 3.2. Thiết lập database và `.env`

- Kiểm tra host/port, kết nối, version MariaDB và quyền cần cho migration trước khi chạy DDL.
- Chế độ database/user đã có: dùng đúng thông tin cung cấp, không drop/recreate schema hoặc reset user/password.
- Chế độ tạo mới: tạo database và user ứng dụng với quyền giới hạn đúng database; validate/quote identifier,
  không cấp quyền global không cần thiết. Credential provisioning chỉ giữ trong memory, không lưu vào `.env`.
- `.env` lưu credential runtime kết nối database và cấu hình server cần thiết. Password Admin không lưu ở `.env`;
  chỉ lưu password hash trong database bằng cơ chế authentication hiện có.
- Installer tự sinh `AUTH_JWT_SECRET` bằng bộ sinh số ngẫu nhiên mật mã của hệ điều hành khi cài lần đầu
  (tối thiểu 32 byte ngẫu nhiên, encode theo contract cấu hình); người dùng không cần nhập.
  Lưu bền vững trong `.env` dự án với quyền `0600`, không hiển thị hoặc ghi secret vào log/journal.
  Nếu đã có secret hợp lệ thì giữ nguyên; restart, update, rollback và chạy lại installer không sinh lại.
  Secret hiện hữu không hợp lệ phải báo lỗi cấu hình, không âm thầm thay để tránh vô hiệu hóa JWT đang dùng.
- Nếu `.env` tồn tại, đọc và kiểm tra cấu hình hiện hữu; không ghi đè tự động. Việc sửa cấu hình phải được
  người dùng chọn rõ trong wizard. Không âm thầm lấy credential từ cấu hình user-global khác.
- Không gửi credential, nội dung `.env`, database hoặc thông tin Admin tới GitHub. GitHub chỉ nhận request tải release;
  kết nối database dùng trực tiếp host người dùng chỉ định. Không thêm telemetry.

### 3.3. Migration, Admin đầu tiên và chạy lại installer

- Thứ tự bắt buộc: cấu hình → kết nối/provision database → migrate → bootstrap Admin → start server → health check.
- Migration dùng runner hiện có và integrity checks; thất bại thì báo bước lỗi đã redaction và không start server.
- Bootstrap dùng service authentication/password hashing và role hiện có sau khi đối chiếu production code;
  không lưu plaintext password, không đặt password mặc định và không seed fixture user vào database thật.
- Dùng khóa bootstrap trong database và transaction tạo user + gán Admin để hai installer không tạo Admin trùng.
  Kiểm tra lại Admin đã tồn tại sau khi giữ khóa, không chỉ kiểm tra trước khi chạy wizard.
- Khi đã có Admin, installer không tự tạo thêm Admin, đổi password hay cấp quyền cho user trùng username/email.
  Chuyển sang chế độ xác minh cài đặt hiện hữu; khôi phục mật khẩu là chức năng riêng.
- Journal chỉ lưu stage và metadata không secret. Nếu migrate xong nhưng tạo Admin lỗi, lần sau tiếp tục từ
  bước chưa hoàn tất; không xóa database để làm lại. Không claim DDL MariaDB luôn rollback được.
- Nếu tạo Admin xong nhưng start server lỗi, giữ tài khoản, `.env` và schema; lần chạy sau chỉ đối soát và thử start,
  không tạo lại tài khoản hay ghi đè password.
- Update/rollback không chạy wizard tạo Admin lần đầu hoặc reset credential. Chỉ setup installation mới cần wizard.

Launcher/updater chỉ tải và xác minh release trước khi chạy executable. Thiết kế rotation trust key và bootstrap upgrade trước khi phát hành stable.

## 4. GitHub Release pipeline

Artifact dự kiến:

```text
forgerust-linux-x86_64
forgerust-server-linux-x86_64
forgerust-installer-linux-x86_64
manifest.json
manifest.sig
```

Manifest chứa version, target, commit SHA, checksum, kích thước, layout version và fingerprint schema tương thích.
Bản đầu tải riêng hai executable có chữ ký/checksum; không cần giải nén archive.
Installer Rust dùng TLS tích hợp; yêu cầu OpenSSL 3 để xác minh Ed25519 và Linux x86_64 với glibc phù hợp artifact build trên Ubuntu 22.04.
Không dùng nhãn `rollback_supported` đơn lẻ thay kiểm tra schema thực tế.

Workflow:

1. Kiểm tra tag/version Cargo khớp, liệt kê source dự kiến commit và các gate phát hành bắt buộc.
2. Build production bằng `cargo build --release --locked` trong môi trường build được chốt.
3. Kiểm tra compatibility hệ thống đích, dependency runtime và smoke test bộ binary đóng gói.
4. Tạo manifest, ký bằng secret CI được quản lý và upload artifact.
5. Publish release khi mọi job bắt buộc PASS; không quảng bá asset còn thiếu thành stable/latest.

`forgerust release` điều phối commit source, push branch/tag, kích hoạt workflow và báo trạng thái. Build/phát hành dùng source của commit/tag trên CI.
Chốt policy version SemVer, prerelease, release notes, retry idempotent và tag đã tồn tại khi triển khai.

## 5. Quy trình update có journal

```text
Kiểm tra release
→ tải staging
→ xác minh manifest/artifact
→ kiểm tra binary, target và schema compatibility
→ kiểm kê server/worker đang chạy
→ drain và dừng các process thuộc phạm vi nâng cấp
→ chạy migration được phép
→ chuyển current
→ khởi động lại đúng root và .env
→ kiểm tra health + version
→ publish install-state thành công
```

- Download/verification hoàn tất trước khi dừng server để giảm downtime.
- Dùng lock xuyên process và journal bền vững cho update/rollback; mỗi phase có intent và kết quả.
- Sau process crash hoặc mất điện, đối soát journal, symlink và process generation trước khi tiếp tục.
- Nếu server ban đầu dừng thì chỉ cài đặt; nếu đang chạy thì restart tự động.
- Kiểm tra PID sở hữu listener và health/version của bộ binary mới, không nhận TCP connect đơn thuần là success.
- Giữ bản cài thành công trước đó cho rollback; dọn staging lỗi và retention có kiểm soát.
- Xử lý worker/MCP process chạy dài: kiểm kê version và chỉ restart/drain process do installation quản lý; không tự kill agent/client ngoài quyền quản lý.
- Không coi cập nhật binary là cơ chế resume tool side effect; giữ nguyên các guard recovery session đã có.

## 6. Rollback và migration database

Rollback binary không tự đảo migration database.

- Ưu tiên migration additive theo expand/contract, giữ compatibility với version trước trong cửa sổ rollback đã công bố.
- Manifest và binary khai báo schema range/capability cần thiết; verifier kiểm tra schema thực tế trước switch.
- Không bỏ migration integrity/checksum validation để binary cũ chạy với schema bất kỳ.
- Nếu update lỗi health check và schema vẫn tương thích bản trước, tự khôi phục `current` và process trước đó.
- Nếu schema không tương thích, không thử chạy binary cũ hoặc tự xóa dữ liệu; báo trạng thái phục hồi và yêu cầu quy trình backup/restore đã chuẩn bị.
- Migration phá tương thích cần kế hoạch maintenance, backup xác minh được và hướng restore riêng trước khi release.
- Journal phải phân biệt migration chưa chạy, đang chạy, thành công và chưa xác nhận; không giả định mọi DDL MariaDB rollback theo transaction.

## 7. Các file/module dự kiến

| Phần | File/thư mục |
|---|---|
| Contract lệnh | `src/cli/command.rs` |
| Điều phối command | `src/cli/commands/release.rs`, `update.rs`, `rollback.rs` |
| Manifest/download/verify/staging/journal | `src/modules/distribution/` |
| Launcher/installer nhỏ | Hai binary mới trong `src/bin/`, đăng ký `Cargo.toml` |
| Setup database/Admin ban đầu | Wizard bootstrap, adapter provisioning và service auth/role hiện hữu sau đối chiếu |
| App state/file confinement | Các adapter `FileService` cho vùng dữ liệu application |
| Resolver `.env` theo dự án | `src/config/control_plane.rs` và startup/CLI call sites liên quan |
| Lifecycle/root/process metadata | `src/cli/commands/server.rs` |
| Health/version/schema compatibility | Bootstrap, health API và migration verifier |
| Workflow phát hành | `.github/workflows/release.yml` |
| Test | Fixture HTTP release, filesystem transaction và process lifecycle disposable |

Đây là inventory dự kiến, cần đối chiếu symbol/caller trước từng thay đổi; không tạo module trùng trách nhiệm sẵn có.

## 8. Các bước triển khai

1. Chốt manifest, command contract, layout, trust key và release target.
2. Chuẩn hóa resolver `.env` dự án và lifecycle server/worker độc lập working directory.
3. Làm launcher/installer, staging, kiểm tra artifact và wizard database/Admin/migrate trước khi start.
4. Làm GitHub release workflow và lệnh `release`.
5. Làm `update` với journal, drain, migration compatibility và health/version check.
6. Làm `rollback`, tự phục hồi khi update thất bại và recovery journal sau crash.
7. Chạy targeted integration cho download lỗi, checksum/chữ ký sai, layout artifact độc hại, disk full, concurrent update, interruption trước/sau switch, server start lỗi và rollback bị chặn do schema.
8. Tạo prerelease, thử cài trên máy sạch và nâng cấp/rollback từ bản trước rồi mới phát hành stable.

## 9. Tiêu chí nghiệm thu

- Máy sạch cài thành công không cần toolchain Rust/Cargo.
- Wizard thiết lập database, tự migrate và tạo đúng một Admin đầu tiên trước khi server listen; có thể đăng nhập bằng tài khoản vừa tạo.
- Chạy lại installer hoặc chạy hai installer đồng thời không reset password, tạo Admin trùng hay ghi đè `.env`; các nhánh lỗi từng bước có evidence riêng.
- Credential provisioning/Admin không xuất hiện trong artifact, journal, log hoặc arguments process; JWT secret giữ nguyên qua restart/update.
- CLI/server báo cùng version/commit của release, `.env` dự án và dữ liệu được giữ nguyên.
- `update --check` không mutation; update mới nhất và chọn version hoạt động đúng.
- Server đang chạy được nâng cấp và restart đúng root/config; server đang dừng không bị tự khởi động.
- Hai updater không chạy đồng thời; process interruption có thể đối soát, không để installation nửa cũ nửa mới.
- Artifact không hợp lệ bị từ chối trước khi thực thi hoặc dừng server.
- Rollback tương thích hoạt động; schema không tương thích bị chặn với lý do rõ ràng.
- Viewer log hiện tại tiếp tục theo dõi sau restart; trạng thái worker/process được báo chính xác.
- Evidence local, process integration, CI và thử máy sạch được ghi riêng trong báo cáo `-rp`; không lấy targeted PASS để đóng toàn bộ production acceptance.

## Phạm vi hiện tại

Đã bắt đầu triển khai source theo kế hoạch; evidence và giới hạn ghi trong `plan-rp.md`. Chưa tạo tag hoặc publish GitHub Release.

## Bổ sung: release tự commit/push

Lệnh release tại Git root tự chọn source hợp lệ, stage/commit khi có thay đổi, rồi push nguyên tử
branch hiện tại cùng tag. Dry-run không mutation. Không tự đưa secret/runtime/fixture ngoài phạm vi
vào commit; staged path bị loại phải được unstage trước. Không force push hoặc ghi đè tag.
