# Phase 3 Revision 9 — Bounded Release Decision Report

Ngày: 2026-12-01

## Đã thực hiện

- Không sửa bounded search/API behavior đã verified PASS.
- Kiểm tra shell syntax của cả validation script và controlled failure harness.
- Chạy controlled failure-propagation harness cho `fmt`, `check`, `test`:
  - mỗi gate lỗi trả non-zero;
  - fail-fast, không chạy gate sau gate lỗi;
  - stderr/exit behavior được giữ.
- Chạy release validation script từ `/tmp` để xác nhận root resolution.
- Kiểm tra validation output không chứa `DATABASE_URL`, JWT secret, password, token hoặc credential URI.
- Kiểm tra `git diff --check`.
- Giữ CI workflow path/service/readiness configuration từ R8; remote GitHub Actions chưa có run thật trong môi trường này nên không chuyển thành PASS.

## Validation evidence

```text
bash -n scripts/validate-search-phase3.sh                 PASS
bash -n scripts/test-validate-search-phase3-contract.sh   PASS
./scripts/test-validate-search-phase3-contract.sh         PASS
./scripts/validate-search-phase3.sh (from /tmp)           PASS
cargo fmt --check                                         PASS
cargo check --all-targets                                 PASS
cargo test --all-targets --no-fail-fast                   PASS
git diff --check                                           PASS
```

Full local regression không có failure. Migration test yêu cầu database isolated riêng vẫn `ignored`, được ghi nhận riêng và không tính là full capability PASS.

## Release layers

### Bounded MVP — PASS

- Authenticated HTTP search.
- Admin-scoped authorization (`401` missing token, `403` non-admin).
- CLI/HTTP domain parity.
- Cross-project result/candidate isolation.
- Candidate/publication/version/stale policy.
- Bounded query/limit/relation/path validation.
- Structured observability không log secret.
- Local release validation và controlled failure propagation.

### Release infrastructure — PASS local/configured, remote pending

- CI workflow configuration: `PASS` review.
- MariaDB service/readiness configuration: `PASS` configured.
- Local CI-equivalent validation: `PASS`.
- Remote GitHub Actions runtime: `PENDING` vì chưa có run thực tế trong môi trường hiện tại.

### Extended capabilities — DEFERRED/PARTIAL

| Capability | Status | Reason | Reopen when |
|---|---|---|---|
| Per-user membership | DEFERRED | Chưa có product requirement/schema | Có membership policy và negative tests |
| Runtime timeout injection | DEFERRED | Chưa có controlled slow DB harness | Có harness hoặc SLO bắt buộc |
| Metrics backend | DEFERRED | Chưa có telemetry registry/export convention | Application telemetry convention được thêm |
| Production SLO/FULLTEXT | DEFERRED | Chưa có production bottleneck/query-plan evidence | Có SLO và load evidence |
| Cursor pagination | DEFERRED | Bounded top-N đủ cho MVP | Có requirement/degradation evidence |
| Cache | DEFERRED | Chưa có revision-safe contract | Có requirement + invalidation design |
| Tests relation | DEFERRED | Resolution/publication semantics chưa verified | Có authoritative schema/fixture |
| Live graph revision | DEFERRED | Chưa có E2E watcher→worker→reconcile→API harness | Harness E2E ổn định |
| LLM/embedding | Not implemented | Ngoài bounded MVP | Semantic phase riêng được phê duyệt |

## Release decision

`Release validation`: **PASS locally**.

`CI workflow configuration`: **PASS**.

`Remote CI runtime`: **PENDING**.

`Authenticated HTTP Search MVP`: **PASS**.

`Phase 3 bounded product release`: **PASS theo verified scope**.

`Full Phase 3 extended capabilities`: **PARTIAL/DEFERRED**. Không có capability ngoài scope được trình bày thành PASS khi chưa có requirement và evidence tương ứng.
