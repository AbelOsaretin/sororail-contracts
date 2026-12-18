#!/usr/bin/env bash
# Prints a markdown table of contract wasm sizes, with the delta against a base
# build when one is given (#625).
# Usage: wasm_size_report.sh <head-dir> [base-dir]
set -euo pipefail

head_dir="${1:?usage: wasm_size_report.sh <head-dir> [base-dir]}"
base_dir="${2:-}"
shopt -s nullglob

echo "| Contract | Size (bytes) | Base (bytes) | Delta (bytes) |"
echo "|---|---:|---:|---:|"
for file in "$head_dir"/sororail_*.wasm; do
  name=$(basename "$file")
  size=$(stat -c%s "$file")
  base_size="-"
  delta="-"
  if [[ -n "$base_dir" && -f "$base_dir/$name" ]]; then
    base_size=$(stat -c%s "$base_dir/$name")
    delta=$(printf '%+d' $((size - base_size)))
  fi
  echo "| ${name%.wasm} | $size | $base_size | $delta |"
done
