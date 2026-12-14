set -euo pipefail

sqlx_pool_test_output=$(
  cargo test --locked -p readonly_pool --lib \
    test::pool_release_try_acquire_stress_never_underflows_num_idle \
    -- --exact --color never
) || {
  printf '%s\n' "$sqlx_pool_test_output"
  exit 1
}
printf '%s\n' "$sqlx_pool_test_output"
if ! grep -Fq 'test result: ok. 1 passed;' <<< "$sqlx_pool_test_output"; then
  echo "Expected the sqlx-core pool underflow regression test to run and pass" >&2
  exit 1
fi
