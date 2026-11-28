#!/bin/sh
# Test duplex server. Loopback only. Default port 7882.
# Does not start, stop, or bind the live 7881 service.
#
# Usage: horbm-poc/scripts/run-turn-test.sh [port] [extra samantha-local args]
# Same process as scripts/start-galion-one.sh. Optional files turn on when
# they are already on disk. 7881 is refused.
# Exit 0: Ctrl-C. Exit 1: refused port, toolchain, or build. Exit 2: bad usage.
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
exec "$ROOT/scripts/start-galion-one.sh" --port "$PORT" "$@"
