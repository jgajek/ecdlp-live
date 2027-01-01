#!/bin/bash
# opt4 benchmark matrix: one-walk vs x2 (two interleaved walk batches per CUDA
# thread) at full occupancy, negation-orbit ECDLP-96 and plain ECDLP-80.
# Usage: scripts/bench-2walk.sh   env: SECS=30 REPEATS=2 OUT=~/bench-2walk-20261214.txt
# Thread counts fill exactly one wave on a 170-SM RTX 5090 (128-thread blocks):
#   1-walk 90/94 regs -> 5 blocks/SM -> 108800 threads (106496 = previous best)
#   x2 r96 (96 regs)          -> 5 blocks/SM -> 108800 CUDA threads = 217600 columns
#   x2 / r128 / noshare (~128) -> 4 blocks/SM ->  87040 CUDA threads = 174080 columns
#   x2 r160 (146 regs)        -> 3 blocks/SM ->  65280 CUDA threads = 130560 columns
# Never touches ~/ecdlp-live or ~/.local/bin/ecdlp.
set -u
REPO=$(cd "$(dirname "$0")/.." && pwd)
B=${B:-$HOME/src/ecdlp-x2-target/release/ecdlp}
OUT=${OUT:-$HOME/bench-2walk-20261214.txt}
SECS=${SECS:-30}; REPEATS=${REPEATS:-2}
export LD_LIBRARY_PATH=${LD_LIBRARY_PATH:-/home/jok/ecdlp-live-nvrtc/lib/python3.14/site-packages/nvidia/cuda_nvrtc/lib}
if pgrep -f "ecdlp cluster" >/dev/null && [ "${FORCE:-0}" != 1 ]; then
  echo "An 'ecdlp cluster' process is running (GPU busy); not benchmarking. Set FORCE=1 to override."; exit 1
fi
{
echo "host=$(hostname) bin=$(sha256sum "$B" | cut -c1-8) commit=$(git -C "$REPO" rev-parse --short HEAD) start=$(date +%T)"
nvidia-smi --query-gpu=name,utilization.gpu,memory.used --format=csv,noheader
} | tee -a "$OUT"
for cn in "ecdlp-96 1" "ecdlp-80 0"; do
  set -- $cn; curve=$1; neg=$2
  for cfg in "1 - 108800" "1 - 106496" "2 r96 217600" "2 - 174080" "2 r128 174080" "2 noshare 174080" "2 r160 130560"; do
    set -- $cfg; wpt=$1; var=$2; t=$3; [ "$var" = - ] && var=""
    for run in $(seq "$REPEATS"); do
      args=(bench-cuda --curve "$curve" --seconds "$SECS" --device 0 --gpu-threads "$t")
      [ "$neg" = 1 ] && args+=(--negation-orbit)
      res=$(ECDLP_CUDA_WALKS_PER_THREAD=$wpt ECDLP_CUDA_X2_VARIANT=$var "$B" "${args[@]}" 2>/tmp/bench-2walk.err | tail -1)
      kern=$(grep -o 'opt4: [^,]*' /tmp/bench-2walk.err | head -1)
      echo "curve=$curve t=$t neg=$neg wpt=$wpt variant=${var:-uncapped} run=$run ${kern:+[$kern] }$res" | tee -a "$OUT"
    done
  done
done
echo "end=$(date +%T)" | tee -a "$OUT"
