---
pr: 10919
title: "fix(passwords): accept absent username slots and trace lookup failures"
date: 2026-11-16
area: "passwords"
crates:
  - "passwords"
  - "web"
paths:
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "crates/passwords/AGENTS.md"
  - "crates/passwords/src/domain/models.rs"
  - "crates/passwords/src/domain/service.rs"
  - "crates/passwords/src/inbound/router.rs"
  - "crates/passwords/src/outbound/openbao.rs"
  - "crates/passwords/src/outbound/openbao/test.rs"
  - "crates/passwords/src/outbound/openbao/test/username.rs"
  - "docs/agent-guide/passwords.md"
severity: user-facing
source: enriched
---

# fix(passwords): accept absent username slots and trace lookup failures

[#10919](https://github.com/macro-inc/macro/pull/10919), merged 2026-11-16.

## Symptom

Reading or copying a username could return `vault_unavailable` for a vault item with no username field.

## Root cause

The provider username projection required the field, even though an empty username was valid.

## Fix

Default an absent username to an empty string and retain validation for malformed values. Add categorical outcomes and fixed failure codes to username telemetry without recording values.

## How it was found

_not recorded_

## Prevention

`crates/passwords/src/outbound/openbao/test/username.rs` covers the provider projection, and `features/passwords/tests/source.test.ts` covers lookup failure tracing.

## Prior art

None found.
