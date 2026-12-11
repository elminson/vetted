#!/usr/bin/env bash
# Converts the FastAPI reference app and checks, against the real FastAPI app, that:
#   1. the generated app alone rejects bad input exactly like FastAPI;
#   2. under `fastapi2vetted serve`, every request answers exactly like FastAPI;
#   3. once a handler is ported, Rust answers it and the rest still match.
set -euo pipefail
cd "$(dirname "$0")"
ROOT=$(cd ../.. && pwd)
REF_DIR="$ROOT/conformance/fastapi_ref"
OUT=${OUT:-$(mktemp -d)/bench-api}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$OUT/target}
REF_PORT=${REF_PORT:-18031}
APP_PORT=${APP_PORT:-18030}
REF=""
APP=""
trap 'kill $REF $APP 2>/dev/null; wait 2>/dev/null' EXIT

wait_ready() {
  for _ in $(seq 300); do curl -sf "http://127.0.0.1:$1/openapi.json" >/dev/null && return; sleep 0.2; done
  echo "nothing answered on port $1" >&2
  return 1
}

stop_app() {
  kill "$APP"
  wait "$APP" 2>/dev/null || true
  APP=""
}

parity() {
  python3 "$ROOT/conformance/parity.py" "$@" "http://127.0.0.1:$REF_PORT" "http://127.0.0.1:$APP_PORT"
}

uv run --quiet fastapi2vetted main:app --app-dir "$REF_DIR" --out "$OUT" --vetted-path "$ROOT"
(cd "$OUT" && cargo fmt --check && cargo clippy --quiet -- -D warnings && cargo build --quiet --release)

uv run --quiet --with fastapi --with "uvicorn[standard]" --directory "$REF_DIR" \
  uvicorn main:app --port "$REF_PORT" --log-level warning &
REF=$!
wait_ready "$REF_PORT"

echo "== generated app alone: validation"
ADDR=127.0.0.1:$APP_PORT "$CARGO_TARGET_DIR/release/bench-api" >/dev/null &
APP=$!
wait_ready "$APP_PORT"
parity --validation-only
stop_app

echo "== fastapi2vetted serve, nothing ported: every request"
uv run --quiet fastapi2vetted serve main:app --app-dir "$REF_DIR" --project "$OUT" --port "$APP_PORT" &
APP=$!
wait_ready "$APP_PORT"
parity
stop_app

echo "== fastapi2vetted serve, read_item ported"
python3 - "$OUT/src/handlers.rs" <<'EOF'
import sys
path = sys.argv[1]
source = open(path).read()
stub = "-> Result<Json<ReadItem>, HttpError> {\n    Err(not_ported())\n}"
assert stub in source
open(path, "w").write(source.replace(stub, "-> Result<Json<ReadItem>, HttpError> {\n    Ok(Json(ReadItem { item_id, q: query.q }))\n}"))
EOF
uv run --quiet fastapi2vetted serve main:app --app-dir "$REF_DIR" --project "$OUT" --port "$APP_PORT" &
APP=$!
wait_ready "$APP_PORT"
parity
if curl -sD - -o /dev/null "http://127.0.0.1:$APP_PORT/items/5" | grep -qi '^server: uvicorn'; then
  echo "FAIL: the ported route was answered by FastAPI" >&2
  exit 1
fi
curl -sD - -o /dev/null -XPOST "http://127.0.0.1:$APP_PORT/items" -H 'content-type: application/json' \
  -d '{"name":"pen","price":2}' | grep -qi '^server: uvicorn' || { echo "FAIL: an unported route was not forwarded" >&2; exit 1; }
echo "ok   ported route answered by Rust, unported route by FastAPI"
