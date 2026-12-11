#!/usr/bin/env bash
# Benchmarks the FastAPI reference app against its vetted port on the same endpoints.
# Usage: bench/run.sh [workers]   (default 1). Needs wrk and uv.
set -euo pipefail
cd "$(dirname "$0")/.."
WORKERS=${1:-1}
PORT=${PORT:-18111}
DURATION=${DURATION:-10s}
CONNECTIONS=${CONNECTIONS:-64}
VALID='{"name":"pen","price":2.5,"tax":0.5}'
INVALID='{"name":"","price":-1}'

cargo build --quiet --release --example items

# Starts one app in the background and prints its PID once it answers.
start() {
  if [ "$1" = fastapi ]; then
    uv run --quiet --with fastapi --with "uvicorn[standard]" --directory conformance/fastapi_ref \
      uvicorn main:app --port "$PORT" --workers "$WORKERS" --log-level warning --no-access-log \
      >/dev/null 2>&1 &
  else
    TOKIO_WORKER_THREADS=$WORKERS PORT=$PORT target/release/examples/items >/dev/null 2>&1 &
  fi
  local pid=$!
  for _ in $(seq 100); do curl -sf "http://127.0.0.1:$PORT/openapi.json" >/dev/null && break; sleep 0.2; done
  echo "$pid"
}

# Total resident memory, in MB, of a process and all its descendants.
rss_mb() {
  local pids=() frontier=("$1") next
  while [ ${#frontier[@]} -gt 0 ]; do
    pids+=("${frontier[@]}")
    next=()
    for p in "${frontier[@]}"; do
      while read -r child; do next+=("$child"); done < <(pgrep -P "$p" || true)
    done
    frontier=("${next[@]+"${next[@]}"}")
  done
  ps -o rss= -p "$(IFS=,; echo "${pids[*]}")" | awk '{s += $1} END {printf "%.0f", s / 1024}'
}

stop() {
  pkill -P "$1" 2>/dev/null || true
  kill "$1" 2>/dev/null || true
  while lsof -ti "tcp:$PORT" >/dev/null; do sleep 0.3; done
}

# Warms up, then prints req/s, p50/p95/p99 in ms and the non-2xx count.
load() {
  local path=$1 body=$2
  BODY=$body wrk -t2 -c"$CONNECTIONS" -d3s -s bench/report.lua "http://127.0.0.1:$PORT$path" >/dev/null
  BODY=$body wrk -t4 -c"$CONNECTIONS" -d"$DURATION" -s bench/report.lua "http://127.0.0.1:$PORT$path" \
    | awk '/^RESULT/ {printf "%9s %8s %8s %8s %10s", $2, $3, $4, $5, $7}'
}

printf "%-8s %-14s %9s %8s %8s %8s %10s\n" app endpoint req/s p50ms p95ms p99ms non-2xx
for app in fastapi vetted; do
  pid=$(start "$app")
  printf "%-8s %-14s %s\n" "$app" "GET" "$(load "/items/42?q=hello" "")"
  printf "%-8s %-14s %s\n" "$app" "POST valid" "$(load /items "$VALID")"
  printf "%-8s %-14s %s\n" "$app" "POST 422" "$(load /items "$INVALID")"
  printf "%-8s memory %s MB\n" "$app" "$(rss_mb "$pid")"
  stop "$pid"
done
