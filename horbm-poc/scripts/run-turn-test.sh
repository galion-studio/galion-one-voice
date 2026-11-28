#!/bin/sh
# Test duplex server. Loopback only. Default port 7882.
# Does not start, stop, or bind the live 7881 service.
#
# Usage: horbm-poc/scripts/run-turn-test.sh [port] [extra samantha-local args]
# Exit codes are run-duplex.sh: 0 stopped with Ctrl-C, 1 toolchain, env, or build.
set -eu
PORT=7882
if [ "$#" -gt 0 ] && printf '%s' "$1" | grep -Eq '^[0-9]+$'; then
  PORT=$1
  shift
fi
if [ "$PORT" = "7881" ]; then
  echo "run-turn-test: 7881 is the live service. Use 7882." >&2
  exit 1
fi
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
exec "$ROOT/horbm-poc/scripts/run-duplex.sh" "$PORT" "$@"
