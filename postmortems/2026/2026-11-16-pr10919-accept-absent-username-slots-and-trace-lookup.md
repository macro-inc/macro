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
source: backfilled
---

# fix(passwords): accept absent username slots and trace lookup failures

[#10919](https://github.com/macro-inc/macro/pull/10919), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Username-only reads reject a missing stored username field as `vault_unavailable`, even though an empty identifier is valid. Default an absent slot to empty and make lookup failures diagnosable without logging values.

## Fix

- Default only the provider's username projection; malformed non-string values still fail. Empty strings already succeed, and no re-import or data rewrite is needed for the username lookup.
- Record `empty`, `present` or `failed` on the domain username span. Warn on username GET/copy failures with the existing fixed error code and HTTP status, using the same mapping as the response.
- Record the original fixed failure code on the browser's `passwords.username` span before mapping it to the visible error. Preserve genuine errors and existing empty-Key rendering.
- Cover missing/empty/malformed provider fields and frontend empty-success/error propagation. Import serialization already emits the username slot for every kind, so it needs no change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/passwords/tests/source.test.ts`

## Prior art

_not recorded_
