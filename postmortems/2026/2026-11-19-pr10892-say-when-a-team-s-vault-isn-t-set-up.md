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
source: enriched
---

# fix(passwords): say when a team's vault isn't set up

[#10892](https://github.com/macro-inc/macro/pull/10892), merged 2026-11-19.

## Symptom

Vault actions for a team without a provisioned vault showed generic server errors, including on every failed import item.

## Root cause

The OpenBao adapter treated the missing-namespace response during team login as general unavailability.

## Fix

The adapter maps that login response to `NotProvisioned` and the password routes return `vault_not_provisioned`. The web vault and import flow display a setup-specific explanation.

## How it was found

_not recorded_

## Prevention

`crates/passwords/src/outbound/openbao/test/not_provisioned.rs` checks the distinction, and `apps/web/src/features/passwords/tests/import-dialog.test.tsx` covers import feedback.

## Prior art

None found.
