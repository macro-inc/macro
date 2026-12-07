set -euo pipefail

bun install --cwd infra --filter internal-pki-stack --frozen-lockfile
bun infra/stacks/internal-pki/interop-fixture.ts |
  cargo test --locked -p macro_rpc --lib kms_provider_leaf_round_trip -- --ignored
