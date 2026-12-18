#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BENCH_DIR="$ROOT_DIR/bench"
REPO_DIR="$BENCH_DIR/fixture-1500"
PUB_DIR="$REPO_DIR/public"
BEETLE_BIN="${BEETLE_BIN:-$ROOT_DIR/target/release/beetle}"

if [[ ! -x "$BEETLE_BIN" ]]; then
  echo "Building release binary..."
  (cd "$ROOT_DIR" && cargo build --release)
fi

echo "==> Generating 1,500-route deterministic fixture..."
python3 "$BENCH_DIR/generate_fixture.py" "$REPO_DIR" 1500

echo ""
echo "==> Sample Beetle output (contradiction + canonical loop + broken link + asset drift):"
"$BEETLE_BIN" fast "$PUB_DIR" --base-url https://acme.example --format llm || true

echo ""
echo "==> Timing benchmark (5 runs, warm filesystem cache):"
if command -v hyperfine >/dev/null 2>&1; then
  CMDS=("$BEETLE_BIN fast $PUB_DIR --base-url https://acme.example --format llm || true")
  if command -v lychee >/dev/null 2>&1; then
    CMDS+=("lychee --offline --no-progress $PUB_DIR || true")
  fi
  hyperfine --warmup 1 --runs 5 "${CMDS[@]}"
else
  python3 - "$BEETLE_BIN" "$PUB_DIR" <<'PY'
import statistics, subprocess, sys, time
bin_path, pub_dir = sys.argv[1], sys.argv[2]
cmd = [bin_path, "fast", pub_dir, "--base-url", "https://acme.example", "--format", "llm"]
subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
times_ms = []
for _ in range(5):
    t0 = time.perf_counter()
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    times_ms.append((time.perf_counter() - t0) * 1000.0)
print(
    f"beetle fast (1,500 routes): mean={statistics.mean(times_ms):.1f}ms  "
    f"median={statistics.median(times_ms):.1f}ms  "
    f"min={min(times_ms):.1f}ms  max={max(times_ms):.1f}ms"
)
PY
fi
