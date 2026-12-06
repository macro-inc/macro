set -euo pipefail
seed=${SEED_INPUT:-}
iters=${ITERS_INPUT:-}
seed=${seed:-$RUN_ID}
iters=${iters:-20000}
if [[ ! $seed =~ ^[0-9]+$ || ! $iters =~ ^[0-9]+$ ]]; then
  echo "::error::seed and iters must be whole numbers"
  exit 2
fi
export CONNECT_FUZZ_SEED=$seed CONNECT_FUZZ_ITERS=$iters
echo "CONNECT_FUZZ_SEED=$seed"
echo "CONNECT_FUZZ_ITERS=$iters"
if ! connect/tooling/test.sh; then
  echo "::error::replay locally with: CONNECT_FUZZ_SEED=$seed CONNECT_FUZZ_ITERS=$iters just connect-test"
  exit 1
fi
