#!/usr/bin/env bash
set -euo pipefail

network="${STELLAR_NETWORK:-local}"
source="${STELLAR_SOURCE:-quickstart-admin}"
wasm_dir="${WASM_DIR:-target/wasm32v1-none/release}"

batch_payout_id=""
for wasm in "$wasm_dir"/sororail_{escrow,stream,vesting,recurring,batch_payout}.wasm; do
  contract_id="$(stellar contract deploy --wasm "$wasm" --source "$source" --network "$network")"
  case "$contract_id" in
    C*) echo "deployed $(basename "$wasm"): $contract_id" ;;
    *) echo "unexpected contract id for $wasm: $contract_id" >&2; exit 1 ;;
  esac
  if [[ "$(basename "$wasm")" == "sororail_batch_payout.wasm" ]]; then
    batch_payout_id="$contract_id"
  fi
done

# Live call on a contract that needs no initialization. `set -e` makes a failed call exit non-zero.
# The other contracts need init arguments and are not invoked here yet (see #618).
max_recipients="$(stellar contract invoke --id "$batch_payout_id" --source "$source" --network "$network" -- max_recipients)"
if ! [[ "$max_recipients" =~ ^[0-9]+$ ]]; then
  echo "unexpected max_recipients output: $max_recipients" >&2
  exit 1
fi
echo "batch_payout max_recipients: $max_recipients"
