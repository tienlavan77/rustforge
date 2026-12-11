#!/usr/bin/env bash
# Phase 4 release validation: edit workspace, publication, worker, and search gates.
# Kiểm tra Phase 4: workspace edit, publication, worker và search.

set -euo pipefail

# Resolve the repository root so every CI invocation uses the checked-out source.
# Xác định root repository để mọi lần chạy CI dùng đúng source đã checkout.
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

# Run one bounded gate and preserve its exact exit status for CI.
# Chạy một gate có giới hạn và giữ nguyên exit code cho CI.
run_gate() {
    local name="$1"
    shift
    printf '[phase4] %s ...\n' "$name"
    if "$@"; then
        printf '[phase4] %s: PASS\n' "$name"
    else
        local status=$?
        printf '[phase4] %s: FAIL (exit %s)\n' "$name" "$status" >&2
        return "$status"
    fi
}

# Keep formatting, compilation, diff hygiene, and ordinary clippy explicit.
# Giữ format, compile, diff hygiene và clippy thường minh bạch.
run_gate format cargo fmt --all --check
run_gate check cargo check --all-targets
run_gate diff git diff --check
run_gate clippy cargo clippy --lib --tests

# Validate the durable workspace transaction boundary before integration targets.
# Kiểm tra boundary transaction workspace bền vững trước các integration target.
run_gate workspace_transaction cargo test --lib workspace_transaction --no-fail-fast -- --test-threads=1

# Validate the four regression targets repaired in Revisions 10 and 11.
# Kiểm tra bốn regression target đã sửa ở Revision 10 và 11.
run_gate regression_targets cargo test \
    --test mcp_cli_tools_local_mutation \
    --test projects_api \
    --test search_api \
    --test search_benchmark \
    --no-fail-fast -- --test-threads=1

# Validate the Phase 4 worker, edit, MCP, and search production suites serially.
# Kiểm tra tuần tự các suite production Phase 4 về worker, edit, MCP và search.
run_gate phase4_targets cargo test \
    --test code_grep \
    --test mcp_stdio \
    --test edit_workspace \
    --test worker_watcher \
    --test search_code \
    --no-fail-fast -- --test-threads=1

# Run the complete target matrix serially; ignored tests remain visible in CI output.
# Chạy toàn bộ target tuần tự; test ignored vẫn phải hiển thị trong output CI.
run_gate all_targets cargo test --all-targets --no-fail-fast -- --test-threads=1
