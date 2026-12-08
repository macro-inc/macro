set -euo pipefail

bun install --cwd infra --filter internal-pki-stack --frozen-lockfile
rpc_test_output=$(
  bun infra/stacks/internal-pki/interop-fixture.ts |
    cargo test --locked -p macro_rpc --lib tls::test::kms_provider_leaf_round_trip -- --exact --ignored --color never
) || {
  printf '%s\n' "$rpc_test_output"
  exit 1
}
printf '%s\n' "$rpc_test_output"
if ! grep -Fq 'test result: ok. 1 passed;' <<< "$rpc_test_output"; then
  echo "Expected the exact KMS mTLS test to run and pass" >&2
  exit 1
fi
