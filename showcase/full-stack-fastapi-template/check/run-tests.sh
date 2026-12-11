#!/usr/bin/env bash
# Runs the template's own test suite against the app at $GATEWAY_URL instead of in-process.
# Usage: TEMPLATE=path/to/full-stack-fastapi-template GATEWAY_URL=http://127.0.0.1:8000 check/run-tests.sh
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
cd "${TEMPLATE:?set TEMPLATE to your full-stack-fastapi-template checkout}/backend"
uv run python app/initial_data.py >/dev/null
PYTHONPATH="$HERE" uv run pytest -q -p no:cacheprovider -p gateway_client -x
