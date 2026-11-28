#!/bin/sh
# Laptop main gate for the optional-all crates.
# One command. It does not start a server, does not bind a port, and does
# not touch the live process on 7881.
#
# Crates, in order:
#   samantha-local-server --features piper
#   horbm-duplex-poc
#   horbm-prefix
#   m2-expressive
#   s2-speak
#   galion-sam-asr
#
# samantha-local-server and horbm-duplex-poc compile m2-expressive.
# That build needs the FARGAN tables. If they are missing, those three
# rows are not compiled. The script says how to fetch them and still
# runs the other three crates.
#
# rustc 1.100.1 (CHIMERA is edition 2024). rustc 1.85 cannot compile
# the duplex crate.
#
# Exit 0: every crate's tests exited 0, and the FARGAN tables were present.
# Exit 1: a crate failed to compile or a test failed, or rustc 1.100.1
#         is not installed.
# Exit 2: FARGAN tables are missing and every crate that could run exited 0.
#
# The markdown table is printed at the end and written to
# /mnt/g/galion/work/tmp/main-gate.md. A count that was not produced is
# the words "not measured".
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
export RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
export TMPDIR=/mnt/g/galion/work/tmp
export CARGO_TERM_COLOR=never

if ! mkdir -p "$TMPDIR/main-gate"; then
  echo "main-gate: cannot create $TMPDIR" >&2
  exit 1
fi

TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ ! -x "$TOOLCHAIN/cargo" ] || [ ! -x "$TOOLCHAIN/rustc" ]; then
  echo "main-gate: rustc 1.100.1 not found at $TOOLCHAIN" >&2
  echo "main-gate: install it with RUSTUP_HOME=$RUSTUP_HOME rustup toolchain install 1.100.1 --profile minimal" >&2
  exit 1
fi
export PATH="$TOOLCHAIN:$PATH"

FARGAN_C="$ROOT/horbm-poc/data/fargan/fargan_data.c"
FARGAN_H="$ROOT/horbm-poc/data/fargan/fargan_data.h"
FARGAN_OK=0
if [ -f "$FARGAN_C" ] && [ -f "$FARGAN_H" ]; then
  FARGAN_OK=1
fi

REPORT="$TMPDIR/main-gate.md"
ROWS="$TMPDIR/main-gate/rows"
: >"$ROWS"

need_fargan() {
  case "$1" in
    samantha-local-server | horbm-duplex-poc | m2-expressive) return 0 ;;
    *) return 1 ;;
  esac
}

# Sum one cargo "test result" field. Prints "not measured" when cargo
# did not print a summary (compile error, or the crate was skipped).
field_sum() {
  log=$1
  label=$2
  if ! grep -q 'test result:' "$log" 2>/dev/null; then
    echo "not measured"
    return
  fi
  grep 'test result:' "$log" | grep -oE "[0-9]+ $label" | awk '{s += $1} END {printf "%d\n", s + 0}'
}

run_crate() {
  name=$1
  manifest=$2
  features=$3
  log="$TMPDIR/main-gate/${name}.log"
  note=""
  if need_fargan "$name" && [ "$FARGAN_OK" -ne 1 ]; then
    echo "main-gate: skip $name (FARGAN tables missing)" >&2
    cat >"$log" <<EOF
FARGAN weights are missing.
Need $FARGAN_C and $FARGAN_H.
From the repo root, fetch them with:
  sh horbm-poc/m2-expressive/fetch.sh
That writes horbm-poc/data/fargan/ and does not commit the tables.
EOF
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$name" 2 "not measured" "not measured" "not measured" "FARGAN missing. sh horbm-poc/m2-expressive/fetch.sh" >>"$ROWS"
    return
  fi

  echo "main-gate: cargo test $name" >&2
  code=0
  if [ -n "$features" ]; then
    cargo test --manifest-path "$ROOT/$manifest" -p "$name" --features "$features" >"$log" 2>&1 || code=$?
  else
    cargo test --manifest-path "$ROOT/$manifest" -p "$name" >"$log" 2>&1 || code=$?
  fi
  passed=$(field_sum "$log" passed)
  failed=$(field_sum "$log" failed)
  ignored=$(field_sum "$log" ignored)
  if [ "$code" -ne 0 ] && [ "$passed" = "not measured" ]; then
    note="no test summary. see $log"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$code" "$passed" "$failed" "$ignored" "$note" >>"$ROWS"
}

run_crate samantha-local-server voice-stack/Cargo.toml piper
run_crate horbm-duplex-poc horbm-poc/Cargo.toml ""
run_crate horbm-prefix voice-stack/Cargo.toml ""
run_crate m2-expressive horbm-poc/Cargo.toml ""
run_crate s2-speak horbm-poc/Cargo.toml ""
run_crate galion-sam-asr voice-stack/Cargo.toml ""

sha=$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo unknown)
rustc_line=$(rustc --version 2>/dev/null || echo "not measured")
when=$(date -u +%Y-%m-%dT%H:%M:%SZ)

{
  echo "# Laptop main gate"
  echo
  echo "HEAD \`$sha\`"
  echo
  echo "rustc: $rustc_line"
  echo
  echo "When: $when"
  echo
  echo "TMPDIR: $TMPDIR"
  echo
  if [ "$FARGAN_OK" -eq 1 ]; then
    echo "FARGAN tables: present at horbm-poc/data/fargan/"
  else
    echo "FARGAN tables: missing."
    echo
    echo "Fetch them from the repo root, then run this script again:"
    echo
    echo "    sh horbm-poc/m2-expressive/fetch.sh"
    echo
    echo "That writes horbm-poc/data/fargan/fargan_data.c and fargan_data.h."
    echo "Those files stay gitignored."
  fi
  echo
  echo "Passed, failed, and ignored are the sums of every \`test result\` line for that crate (library, bins, integration, doctests). Ignored tests are not failures. A compile error has no summary, so those counts are \`not measured\`."
  echo
  echo "| crate | exit | passed | failed | ignored | note |"
  echo "| --- | --- | --- | --- | --- | --- |"
  while IFS=$(printf '\t') read -r name code passed failed ignored note; do
    echo "| $name | $code | $passed | $failed | $ignored | $note |"
  done <"$ROWS"
  echo
  echo "Logs: $TMPDIR/main-gate/<crate>.log"
} >"$REPORT"

cat "$REPORT"

worst=0
while IFS=$(printf '\t') read -r _name code _p _f _i _note; do
  if [ "$code" -eq 0 ]; then
    continue
  fi
  if [ "$code" -eq 2 ]; then
    if [ "$worst" -eq 0 ]; then
      worst=2
    fi
  else
    worst=1
  fi
done <"$ROWS"

if [ "$FARGAN_OK" -ne 1 ] && [ "$worst" -eq 0 ]; then
  worst=2
fi

exit "$worst"
