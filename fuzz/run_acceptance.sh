#!/usr/bin/env bash
# Linux/CI acceptance runner: cargo-fuzz with ASan, three targets in parallel.
# Usage: fuzz/run_acceptance.sh [seconds]   (default 3600)
set -euo pipefail

SECONDS="${1:-3600}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ART="$ROOT/fuzz/artifacts"
mkdir -p "$ART/corpus"
for target in query_parse fingerprint search; do
    mkdir -p "$ART/$target" "$ART/corpus/$target"
    cp "$ROOT/fuzz/corpus/$target/." "$ART/corpus/$target/"
done

START=$(date +%s)
PIDS=()
for target in query_parse fingerprint search; do
    (
        cd "$ROOT/fuzz"
        cargo +nightly fuzz run --sanitizer address "$target" -- \
            "-max_total_time=$SECONDS" \
            "-timeout=30" \
            "-rss_limit_mb=2048" \
            "-artifact_prefix=$ART/$target/" \
            "$ART/corpus/$target"
    ) >"$ART/$target.log" 2>&1 &
    PIDS+=("$!")
done

STATUS=0
for pid in "${PIDS[@]}"; do
    if ! wait "$pid"; then STATUS=1; fi
done
WALL=$(( $(date +%s) - START ))
{
    echo "window_seconds=$SECONDS"
    echo "wall_clock_seconds=$WALL"
    echo "runner=cargo-fuzz +nightly + ASan"
} >"$ART/summary.txt"
cat "$ART/summary.txt"
exit "$STATUS"