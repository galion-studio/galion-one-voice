#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
#
# Laptop gate for every standalone crate under horbm-core/*/Cargo.toml.
# One command. Tests only. Does not start a server, does not bind a port,
# and does not touch the live process on 7881.
#
# Usage, from the repository root:
#   sh horbm-core/horbm-gate/run-horbm-core-gate.sh
#
# Exit 0: every discovered crate's `cargo test` exited 0 and ran at least one test.
# Exit 1: a crate failed, timed out, ran zero tests, cargo is missing, or no
#         crate was found. A result that was not measured is never printed as PASS.

set -eu

TIMEOUT_S=120
KILL_AFTER_S=5

HERE=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
CORE=$(CDPATH= cd -- "$HERE/.." && pwd)
ROOT=$(CDPATH= cd -- "$CORE/.." && pwd)
GATE_TMP="$CORE/.gate-tmp"
ROWS="$GATE_TMP/rows"
LOCK_DIR="$GATE_TMP/locks"
LOG_DIR="$GATE_TMP/logs"

say() {
  printf '%s\n' "$*"
}

die() {
  printf 'horbm-core-gate: %s\n' "$*" >&2
  exit 1
}

# True when DIR exists (or can be created) and a probe file can be written.
dir_writable() {
  dir=$1
  [ -n "$dir" ] || return 1
  if [ ! -d "$dir" ]; then
    mkdir -p "$dir" 2>/dev/null || return 1
  fi
  [ -d "$dir" ] && [ -w "$dir" ] || return 1
  probe="$dir/.horbm-gate-write.$$"
  if ! (: >"$probe") 2>/dev/null; then
    return 1
  fi
  rm -f "$probe"
  return 0
}

now_cs() {
  if [ -r /proc/uptime ]; then
    awk '{ printf "%d\n", $1 * 100 }' /proc/uptime
  else
    echo $(($(date +%s) * 100))
  fi
}

elapsed_s() {
  start_cs=$1
  end_cs=$2
  awk -v a="$start_cs" -v b="$end_cs" 'BEGIN {
    d = (b - a) / 100
    if (d < 0) d = 0
    printf "%.2f\n", d
  }'
}

restore_locks() {
  [ -d "$LOCK_DIR" ] || return 0
  for saved in "$LOCK_DIR"/*; do
    [ -e "$saved" ] || continue
    name=$(basename "$saved")
    crate_dir="$CORE/$name"
    dest="$crate_dir/Cargo.lock"
    case "$name" in
      *.absent)
        crate=$(basename "$name" .absent)
        rm -f "$CORE/$crate/Cargo.lock"
        ;;
      *)
        if [ -d "$crate_dir" ]; then
          cp "$saved" "$dest"
        fi
        ;;
    esac
  done
}

cleanup() {
  restore_locks
  if [ -n "${GATE_TMP:-}" ] && [ -d "$GATE_TMP" ]; then
    rm -rf "$GATE_TMP"
  fi
}

trap cleanup EXIT INT TERM

# Drop a leftover temp tree from a killed previous run so git stays clean.
if [ -d "$GATE_TMP" ]; then
  rm -rf "$GATE_TMP"
fi
mkdir -p "$GATE_TMP" "$LOCK_DIR" "$LOG_DIR" "$GATE_TMP/tmp" "$GATE_TMP/target"
: >"$ROWS"

# Laptop WSL images often export a read-only CARGO_HOME and TMPDIR.
# Fall back into the repo temp tree so the gate runs with no manual exports.
EFFECTIVE_CARGO_HOME=${CARGO_HOME:-"$HOME/.cargo"}
if dir_writable "$EFFECTIVE_CARGO_HOME"; then
  if [ -n "${CARGO_HOME:-}" ]; then
    export CARGO_HOME
  fi
else
  mkdir -p "$GATE_TMP/cargo"
  export CARGO_HOME="$GATE_TMP/cargo"
  say "horbm-core-gate: CARGO_HOME $EFFECTIVE_CARGO_HOME is not writable; using $CARGO_HOME"
fi

EFFECTIVE_TMPDIR=${TMPDIR:-/tmp}
if dir_writable "$EFFECTIVE_TMPDIR"; then
  TMPDIR="$EFFECTIVE_TMPDIR"
  export TMPDIR
else
  TMPDIR="$GATE_TMP/tmp"
  export TMPDIR
  say "horbm-core-gate: TMPDIR $EFFECTIVE_TMPDIR is not writable; using $TMPDIR"
fi
TMP="$TMPDIR"
TEMP="$TMPDIR"
export TMP TEMP

# Keep crate directories free of target/ output from this run.
export CARGO_TARGET_DIR="$GATE_TMP/target"
export CARGO_TERM_COLOR=never

if ! command -v cargo >/dev/null 2>&1; then
  if [ -z "${RUSTUP_HOME:-}" ] && [ -d /opt/galion/rustup ]; then
    export RUSTUP_HOME=/opt/galion/rustup
  fi
  if [ -d "${RUSTUP_HOME:-/opt/galion/rustup}/toolchains" ]; then
    for bindir in "${RUSTUP_HOME:-/opt/galion/rustup}"/toolchains/*/bin; do
      if [ -x "$bindir/cargo" ]; then
        PATH="$bindir:$PATH"
        export PATH
        break
      fi
    done
  fi
  if [ -x "$HOME/.cargo/bin/cargo" ]; then
    PATH="$HOME/.cargo/bin:$PATH"
    export PATH
  fi
fi

command -v cargo >/dev/null 2>&1 || die "cargo not found on PATH"
command -v timeout >/dev/null 2>&1 || die "timeout (coreutils) not found on PATH"

# Discover standalone crates: horbm-core/<name>/Cargo.toml. Skip this harness.
CRATES=""
CRATE_COUNT=0
for manifest in "$CORE"/*/Cargo.toml; do
  [ -f "$manifest" ] || continue
  crate_dir=$(dirname "$manifest")
  name=$(basename "$crate_dir")
  case "$name" in
    horbm-gate | .gate-tmp) continue ;;
  esac
  CRATES="$CRATES $name"
  CRATE_COUNT=$((CRATE_COUNT + 1))
done

say "horbm-core gate"
say "root=$ROOT"
say "cargo=$(command -v cargo)"
say "CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}"
say "TMPDIR=${TMPDIR:-/tmp}"
say "CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
say "timeout_s=$TIMEOUT_S"
say "crates=$CRATE_COUNT"
say ""

if [ "$CRATE_COUNT" -eq 0 ]; then
  say "horbm-core-gate: no crate found at horbm-core/*/Cargo.toml"
  say ""
  say "crate                 result    elapsed_s"
  say "--------------------  --------  ---------"
  say "(none)                FAIL      0.00"
  exit 1
fi

worst=0

for name in $CRATES; do
  manifest="$CORE/$name/Cargo.toml"
  log="$LOG_DIR/$name.log"
  lock="$CORE/$name/Cargo.lock"

  if [ -f "$lock" ]; then
    cp "$lock" "$LOCK_DIR/$name"
  else
    : >"$LOCK_DIR/$name.absent"
  fi

  say "horbm-core-gate: cargo test $name"
  start_cs=$(now_cs)
  code=0
  timeout -k "$KILL_AFTER_S" "$TIMEOUT_S" \
    cargo test --manifest-path "$manifest" >"$log" 2>&1 || code=$?
  end_cs=$(now_cs)
  secs=$(elapsed_s "$start_cs" "$end_cs")

  result=FAIL
  if [ "$code" -eq 124 ] || [ "$code" -eq 137 ]; then
    result=TIMEOUT
    worst=1
  elif [ "$code" -eq 0 ]; then
    tests=0
    if grep -q 'test result:' "$log" 2>/dev/null; then
      # cargo prints: test result: ok. N passed; M failed; ...
      tests=$(grep 'test result:' "$log" | awk '{ p += $4; f += $6 } END { printf "%d\n", p + f + 0 }')
    fi
    if [ "${tests:-0}" -eq 0 ]; then
      result=FAIL
      worst=1
      printf 'horbm-core-gate: %s ran 0 tests\n' "$name" >&2
    else
      result=PASS
    fi
  else
    result=FAIL
    worst=1
  fi

  printf '%s\t%s\t%s\n' "$name" "$result" "$secs" >>"$ROWS"

  if [ "$result" != PASS ]; then
    printf 'horbm-core-gate: %s %s (exit %s, %s s). Last log lines:\n' \
      "$name" "$result" "$code" "$secs" >&2
    tail -n 40 "$log" >&2 || true
  fi

  # Restore this crate's lock state before the next crate, and before exit.
  if [ -f "$LOCK_DIR/$name" ]; then
    cp "$LOCK_DIR/$name" "$lock"
  else
    rm -f "$lock"
  fi
done

say ""
say "crate                 result    elapsed_s"
say "--------------------  --------  ---------"
while IFS=$(printf '\t') read -r name result secs; do
  printf '%-20s  %-8s  %9s\n' "$name" "$result" "$secs"
done <"$ROWS"
say ""

if [ "$worst" -eq 0 ]; then
  say "horbm-core-gate: PASS"
  exit 0
fi

say "horbm-core-gate: FAIL"
exit 1
