#!/usr/bin/env bash
# Compares the full-stack template on FastAPI against its vetted port: same database, same requests.
# Usage: TEMPLATE=path/to/full-stack-fastapi-template ./bench.sh   (needs wrk, uv, cargo and the template's database)
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
LUA="$HERE/../../bench/report.lua"
(cd "$HERE/app" && cargo build --quiet --release)
RUST_BIN="${CARGO_TARGET_DIR:-$HERE/app/target}/release/full-stack-template-vetted"
cd "${TEMPLATE:?set TEMPLATE to your full-stack-fastapi-template checkout}/backend"
PYTHON=$(uv run python -c "import sys; print(sys.executable)")
PORT=18090; DURATION=${DURATION:-10s}; CONN=${CONN:-16}
PW=$(sed -n 's/^FIRST_SUPERUSER_PASSWORD=//p' ../.env | tr -d '"')
LOGIN_LUA=$(mktemp); cat > $LOGIN_LUA <<LUA
wrk.method = "POST"
wrk.body = "username=admin%40example.com&password=$PW"
wrk.headers["Content-Type"] = "application/x-www-form-urlencoded"
$(sed -n '/^done/,$p' $LUA)
LUA

rss() { local all="$1" kids; kids=$(pgrep -P "$1" | tr '\n' ' '); for k in $kids; do all="$all,$k"; done; ps -o rss= -p "$all" | awk '{s+=$1} END {printf "%.0f", s/1024}'; }
start() {
  if [ "$1" = fastapi ]; then
    $PYTHON -m uvicorn app.main:app --port $PORT --workers "$2" --log-level warning --no-access-log >/dev/null 2>&1 &
  else
    ENV_FILE=../.env ADDR=127.0.0.1:$PORT TOKIO_WORKER_THREADS=$2 $RUST_BIN >/dev/null 2>&1 &
  fi
  PID=$!
  for _ in $(seq 150); do curl -sf localhost:$PORT/api/v1/utils/health-check/ >/dev/null && break; sleep 0.2; done
}
stop() { pkill -P $PID 2>/dev/null; kill $PID 2>/dev/null; wait $PID 2>/dev/null; for _ in $(seq 50); do lsof -ti tcp:$PORT >/dev/null || break; sleep 0.2; done; }

uv run python app/initial_data.py >/dev/null 2>&1
start fastapi 1
TOKEN=$(curl -s -X POST localhost:$PORT/api/v1/login/access-token -d "username=admin%40example.com&password=$PW" | python3 -c "import sys,json;print(json.load(sys.stdin)['access_token'])")
COUNT=$(curl -s "localhost:$PORT/api/v1/items/?limit=1" -H "Authorization: Bearer $TOKEN" | python3 -c "import sys,json;print(json.load(sys.stdin)['count'])")
for i in $(seq $((20 - COUNT))); do curl -s -o /dev/null -X POST localhost:$PORT/api/v1/items/ -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' -d "{\"title\":\"item $i\",\"description\":\"bench\"}"; done
ITEM=$(curl -s "localhost:$PORT/api/v1/items/?limit=1" -H "Authorization: Bearer $TOKEN" | python3 -c "import sys,json;print(json.load(sys.stdin)['data'][0]['id'])")
stop

for workers in ${WORKERS_LIST:-1 4}; do
  for app in fastapi vetted; do
    start $app $workers; idle=$(rss $PID)
    for ep in "health /api/v1/utils/health-check/" "me /api/v1/users/me" "items /api/v1/items/?limit=20" "item /api/v1/items/$ITEM"; do
      set -- $ep
      r=$(wrk -t2 -c$CONN -d$DURATION -H "Authorization: Bearer $TOKEN" -s $LUA "http://127.0.0.1:$PORT$2" | grep RESULT)
      echo "$workers $app $1 $r"
    done
    echo "$workers $app memory idle=${idle}MB loaded=$(rss $PID)MB"
    r=$(wrk -t2 -c8 -d$DURATION -s $LOGIN_LUA "http://127.0.0.1:$PORT/api/v1/login/access-token" | grep RESULT)
    echo "$workers $app login $r"
    stop
  done
done
rm -f $LOGIN_LUA
