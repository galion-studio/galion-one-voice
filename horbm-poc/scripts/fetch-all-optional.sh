#!/bin/sh
# Fetch optional expressive files. They land under gitignored paths.
# Safe to re-run. Does not start a server and does not bind a port.
#
#   horbm-poc/s2-speak/data/cmudict.txt.gz     CMUdict for --mouth chimera
#   horbm-poc/data/fargan/fargan_data.c        Xiph FARGAN tables
#   horbm-poc/data/fargan/fargan_data.h
#
# CMUdict is a pronouncing dictionary (BSD-style, permissive), not weights.
# FARGAN code and tables are BSD-3-Clause (permissive).
# Exit 0: both downloads are present (already there, or just fetched).
# Exit non-zero: a download or checksum failed. The server still runs
# without them: chimera uses letter-to-sound, and FARGAN stays off.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
sh "$ROOT/s2-speak/scripts/fetch-dict.sh"
sh "$ROOT/m2-expressive/fetch.sh"
echo "optional expressive files are in place"
