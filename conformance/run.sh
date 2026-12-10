#!/usr/bin/env bash
# Starts the FastAPI reference and the typeroute example, then checks error parity and fuzzes the spec.
set -euo pipefail
cd "$(dirname "$0")/.."
REF_PORT=${REF_PORT:-18011}
APP_PORT=${APP_PORT:-18010}
EXAMPLES=${EXAMPLES:-200}

cargo build --release --example items
uv run --quiet --with fastapi --with "uvicorn[standard]" --directory conformance/fastapi_ref \
  uvicorn main:app --port "$REF_PORT" --log-level warning &
REF=$!
PORT=$APP_PORT target/release/examples/items &
APP=$!
trap 'kill $REF $APP 2>/dev/null' EXIT

for port in "$REF_PORT" "$APP_PORT"; do
  for _ in $(seq 50); do curl -sf "http://127.0.0.1:$port/openapi.json" >/dev/null && break; sleep 0.2; done
done

python3 conformance/parity.py "http://127.0.0.1:$REF_PORT" "http://127.0.0.1:$APP_PORT"
uvx --from schemathesis st run "http://127.0.0.1:$APP_PORT/openapi.json" \
  --url "http://127.0.0.1:$APP_PORT" --checks all --max-examples "$EXAMPLES" -H "x-token: secret"
