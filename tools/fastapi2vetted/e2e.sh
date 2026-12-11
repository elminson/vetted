#!/usr/bin/env bash
# Converts the FastAPI reference app, builds the result, and checks that both reject bad input the same way.
set -euo pipefail
cd "$(dirname "$0")"
ROOT=$(cd ../.. && pwd)
OUT=${OUT:-$(mktemp -d)/bench-api}
REF_PORT=${REF_PORT:-18031}
APP_PORT=${APP_PORT:-18030}

uv run --quiet fastapi2vetted main:app --app-dir "$ROOT/conformance/fastapi_ref" --out "$OUT" --vetted-path "$ROOT"
(cd "$OUT" && cargo fmt --check && cargo clippy --quiet -- -D warnings && cargo build --quiet --release)

uv run --quiet --with fastapi --with "uvicorn[standard]" --directory "$ROOT/conformance/fastapi_ref" \
  uvicorn main:app --port "$REF_PORT" --log-level warning &
REF=$!
ADDR=127.0.0.1:$APP_PORT "${CARGO_TARGET_DIR:-$OUT/target}/release/bench-api" >/dev/null &
APP=$!
trap 'kill $REF $APP 2>/dev/null' EXIT

for port in "$REF_PORT" "$APP_PORT"; do
  for _ in $(seq 100); do curl -sf "http://127.0.0.1:$port/openapi.json" >/dev/null && break; sleep 0.2; done
done

python3 "$ROOT/conformance/parity.py" --validation-only "http://127.0.0.1:$REF_PORT" "http://127.0.0.1:$APP_PORT"
