#!/usr/bin/env bash
# Builds county licence files for every state from an unpacked FCC `l_LMpriv` archive.
# usage: tools/uls/national.sh <unpacked-uls-dir> <out-dir> <as-of YYYY-MM-DD>   (from the repo root)
# Needs cargo, and python with pyshp and shapely. Writes <out-dir>/licenses/us-xx/<county>.json.
set -euo pipefail
uls=$1 out=$2 as_of=$3
tiger=$(mktemp -d)
trap 'rm -rf "$tiger"' EXIT
mkdir -p "$out"
cargo run -q --release -p openradio-uls -- "$uls" --state ALL --as-of "$as_of" --out "$out" 2> "$out/uls.log" || { cat "$out/uls.log"; exit 1; }
tail -1 "$out/uls.log"
# Licences whose county name has no match are placed by coordinates against Census counties.
curl -fSL --retry 4 --retry-delay 5 --retry-all-errors \
  -o "$tiger/county.zip" \
  https://www2.census.gov/geo/tiger/TIGER2025/COUNTY/tl_2025_us_county.zip
sha256sum "$tiger/county.zip"
unzip -q -o "$tiger/county.zip" -d "$tiger"
python tools/uls/resolve_unmatched.py \
  --unmatched "$out/unmatched-licenses.json" \
  --licenses-dir "$out/licenses" \
  --seed data/seed \
  --shapefile "$tiger/tl_2025_us_county.shp" \
  --report "$out/county-resolution-report.json"
