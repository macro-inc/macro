---
pr: 10892
title: "fix(passwords): say when a team's vault isn't set up"
date: 2026-11-19
area: "passwords"
crates:
  - "passwords"
  - "sdk"
  - "starter-agent"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/passwords/components/failure-notice.tsx"
  - "apps/web/src/features/passwords/components/import-steps.tsx"
  - "apps/web/src/features/passwords/context/passwords-context.tsx"
  - "apps/web/src/features/passwords/core/import.ts"
  - "apps/web/src/features/passwords/primitives/import.ts"
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/tests/fake-source.ts"
  - "apps/web/src/features/passwords/tests/import-dialog.test.tsx"
  - "apps/web/src/features/passwords/tests/import.test.ts"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/passwords.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordAgentErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordImportErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/passwords/AGENTS.md"
  - "crates/passwords/Cargo.toml"
  - "crates/passwords/src/domain/agent.rs"
  - "crates/passwords/src/domain/models.rs"
  - "crates/passwords/src/domain/models/import.rs"
  - "crates/passwords/src/domain/service/fakes.rs"
  - "crates/passwords/src/domain/service/import/test.rs"
  - "crates/passwords/src/inbound/agent_router.rs"
  - "crates/passwords/src/inbound/agent_router/test.rs"
  - "crates/passwords/src/inbound/router.rs"
  - "crates/passwords/src/inbound/router/test.rs"
  - "crates/passwords/src/outbound/openbao.rs"
  - "crates/passwords/src/outbound/openbao/test.rs"
  - "crates/passwords/src/outbound/openbao/test/not_provisioned.rs"
  - "crates/passwords/src/outbound/openbao/token_cache.rs"
  - "crates/passwords/src/outbound/openbao/token_cache/test.rs"
  - "docs/development/running-locally.md"
  - "infra/local/openbao/AGENTS.md"
  - "infra/local/openbao/README.md"
  - "infra/local/openbao/bootstrap.py"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/starter-agent/behavior/capabilities/secrets/index.ts"
  - "packages/starter-agent/behavior/capabilities/secrets/test/stub.ts"
  - "packages/starter-agent/behavior/capabilities/secrets/wire.ts"
  - "tooling/just/xtask.just"
  - "tooling/xtask/crates/xtask_local/Cargo.toml"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/passwords_vault.rs"
  - "tooling/xtask/crates/xtask_local/src/local/passwords_vault/test.rs"
severity: user-facing
source: backfilled
---

# fix(passwords): say when a team's vault isn't set up

[#10892](https://github.com/macro-inc/macro/pull/10892), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A team whose OpenBao namespace was never created fails every vault call. OpenBao answers team login with 404 `Namespace`, which was mapped to `Error::Unavailable`, so an import reported every item as "Server error: couldn't save to the vault". Locally, nothing provisions a team at all unless someone runs `bootstrap.py` by hand.

## Fix

- **Backend (`crates/passwords`):** a missing namespace at team login (and only there) becomes `Error::NotProvisioned`. A 404 for a missing item stays `NotFound`. Every passwords route returns HTTP 409 with code `vault_not_provisioned`; the 409 description in the utoipa responses says so. Import items report `vault_not_provisioned`. The `passwords.openbao.authenticate` span now carries `team_id` and `outcome=not_provisioned`. Tests: a fake OpenBao HTTP server (missing namespace gives NotProvisioned; missing item stays not found; other login failures stay unavailable), the import service with a fake provider, and the inbound status/code table.
- **Web:** the passwords client maps the code to a typed `notProvisioned` failure and to a non-retryable `not_provisioned` import reason. The vault view shows "This team's vault isn't set up yet." The import result groups those items under that reason and never resends them.
- **Local stopgap (`xtask_local`, `infra/local/openbao`):** after the stack is up, every existing team is provisioned through the idempotent `bootstrap.py`, which now takes `--team-id` repeatedly and keeps its loopback guard. For a team created later, run `just passwords_provision [--instance <name>]`. It is documented in the OpenBao README and in running-locally.
- Regenerated `openapi.json`, zod and the SDK storage types.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/passwords/tests/fake-source.ts`
- `apps/web/src/features/passwords/tests/import-dialog.test.tsx`
- `apps/web/src/features/passwords/tests/import.test.ts`
- `apps/web/src/features/passwords/tests/source.test.ts`

## Prior art

_not recorded_
