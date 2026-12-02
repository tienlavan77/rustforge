#!/usr/bin/env bash
# Validate fail-fast and exit propagation without touching the real Cargo project.
# Kiểm tra fail-fast và truyền exit code mà không đụng project Cargo thật.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
temp_dir="$(mktemp -d)"
trap 'rm -rf "$temp_dir"' EXIT
mkdir -p "$temp_dir/bin"

cat > "$temp_dir/bin/cargo" <<'FAKE_CARGO'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >> "${FAKE_CARGO_LOG:?}"
if [[ "${FAKE_CARGO_FAIL:-}" == "$1" ]]; then
    exit 17
fi
FAKE_CARGO
chmod +x "$temp_dir/bin/cargo"

for failed_gate in fmt check test; do
    log_file="$temp_dir/${failed_gate}.log"
    if ! FAKE_CARGO_FAIL="$failed_gate" FAKE_CARGO_LOG="$log_file" PATH="$temp_dir/bin:$PATH" \
        "$repo_root/scripts/validate-search-phase3.sh" >/dev/null 2>&1; then
        actual_count="$(wc -l < "$log_file")"
        expected_count=$([[ "$failed_gate" == fmt ]] && echo 1 || ([[ "$failed_gate" == check ]] && echo 2 || echo 3))
        if [[ "$actual_count" -ne "$expected_count" ]]; then
            echo "Expected fail-fast after $failed_gate, got $actual_count cargo calls" >&2
            exit 1
        fi
    else
        echo "Expected validation to fail for gate $failed_gate" >&2
        exit 1
    fi
done

echo "Phase 3 validation contract: PASS"
