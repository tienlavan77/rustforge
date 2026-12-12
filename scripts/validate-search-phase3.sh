#!/usr/bin/env bash
# Phase 3 release validation: formatting, compilation, and full regression.
# Kiểm tra release Phase 3: format, compile và toàn bộ regression.

set -euo pipefail

# Resolve the repository root so the script is safe from any working directory.
# Xác định root repository để script chạy an toàn từ mọi thư mục.
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

# Run one release gate while preserving the command's exit status and output.
# Chạy một release gate, giữ nguyên output và exit status của command.
run_gate() {
    local name="$1"
    shift
    printf '[phase3] %s ...\n' "$name"
    if "$@"; then
        printf '[phase3] %s: PASS\n' "$name"
    else
        local status=$?
        printf '[phase3] %s: FAIL (exit %s)\n' "$name" "$status" >&2
        return "$status"
    fi
}

# Keep the release gate identical locally and in CI.
# Giữ release gate giống nhau khi chạy local và trong CI.
run_gate format cargo fmt --check
run_gate check cargo check --all-targets
run_gate tests cargo test --all-targets --no-fail-fast -- --test-threads=1
