#!/usr/bin/env bash
# T22.3 transport baseline evidence wrapper. Probe envelopes are transport evidence only.
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
MODE=${1:-devnet}
[[ "$MODE" == devnet || "$MODE" == --localhost ]] || { echo 'usage: devnet-direct-test.sh [--localhost]' >&2; exit 2; }
STAMP=$(date -u +%Y%m%dT%H%M%SZ)
BUNDLE="$ROOT/.scratch/devnet-direct-$STAMP"
mkdir -p "$BUNDLE"
COMMIT=$(git rev-parse HEAD)
printf 'commit=%s\nmode=%s\nstarted_utc=%s\n' "$COMMIT" "$MODE" "$STAMP" > "$BUNDLE/metadata.txt"
run_case() {
  local name=$1 script=$2 status
  shift 2
  set +e
  "$ROOT/scripts/$script" "$MODE" "$@" >"$BUNDLE/$name.log" 2>&1
  status=$?
  set -e
  printf 'command=scripts/%s %s\nexit_code=%s\n' "$script" "$MODE" "$status" >> "$BUNDLE/metadata.txt"
  tail -n 30 "$BUNDLE/$name.log" >> "$BUNDLE/metadata.txt"
  local evidence_dir
  evidence_dir=$(sed -n 's/^Evidence: //p' "$BUNDLE/$name.log" | tail -n 1)
  if [[ -n "$evidence_dir" && -d "$evidence_dir" ]]; then
    cp -R "$evidence_dir" "$BUNDLE/$name-raw"
  fi
  ((status == 0)) || { echo "FAIL $name; evidence: $BUNDLE" >&2; return "$status"; }
}
run_case direct-link devnet-link-test.sh
run_case rendezvous devnet-rendezvous-test.sh
echo "PASS transport baseline bundle: $BUNDLE"
echo 'This bundle proves transport probes only; it does not prove application draw/erase.'
