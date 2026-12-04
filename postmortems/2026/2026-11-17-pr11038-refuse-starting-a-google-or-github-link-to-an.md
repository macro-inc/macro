---
pr: 11038
title: "fix(auth): refuse starting a Google or GitHub link to an agent's program"
date: 2026-11-17
area: "auth"
crates:
  - "authentication_service"
  - "macro_authorization"
paths:
  - "crates/macro_authorization/AGENTS.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/link.rs"
  - "services/authentication_service/src/api/middleware/mod.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_link.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_link/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): refuse starting a Google or GitHub link to an agent's program

[#11038](https://github.com/macro-inc/macro/pull/11038), merged 2026-11-17.

## Symptom

Program-attributed and bot requests could start an OAuth flow intended for a person linking a sign-in identity.

## Root cause

The Gmail and GitHub link-start routes lacked a person-only authorization guard.

## Fix

Attach `refuse_program_link` middleware in `authentication_service/src/api/link.rs`. Reject program and bot attribution and require valid authentication before allowing either link start.

## How it was found

_not recorded_

## Prevention

`authentication_service/src/api/middleware/refuse_program_link/test.rs` covers authorization on the link routes.

## Prior art

- [#11015](https://github.com/macro-inc/macro/pull/11015): Applied a person-only check to email sign-in.
