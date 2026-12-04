---
pr: 11047
title: "fix(database-webhooks): refuse creating a webhook to an agent's program"
date: 2026-11-17
area: "database-webhooks"
crates:
  - "database_webhooks"
  - "databases"
  - "sdk"
paths:
  - "Cargo.lock"
  - "crates/database_webhooks/Cargo.toml"
  - "crates/database_webhooks/src/inbound/axum_router.rs"
  - "crates/database_webhooks/src/inbound/axum_router/test.rs"
  - "crates/databases/AGENTS.md"
  - "packages/sdk/src/entities/databases/database.ts"
severity: user-facing
source: backfilled
---

# fix(database-webhooks): refuse creating a webhook to an agent's program

[#11047](https://github.com/macro-inc/macro/pull/11047), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A database webhook's URL is a lasting secret that writes rows into a table as the webhook's creator. A code-mode program could create one and return the URL to the model, or to anyone else. That would give write access that outlives the run.

## Fix

- A route layer on `POST /databases/{id}/webhooks` refuses with 403:
  - a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`);
  - a bot acting for the user.

  A credential that does not verify is rejected by the layer. The message tells the user to create the webhook in Macro.
- Listing, deleting and delivering to webhooks are unchanged. Delivery takes no Macro credential: the token is the credential.
- The SDK's `Database.createWebhook` doc states the refusal in its first sentence, which the code-mode index shows. `crates/databases/AGENTS.md` notes the rule.

Red/green: `a_program_cannot_create_a_webhook` failed on a pass-through layer, where a program got 201. It passes now, a person still gets through, and all six router tests pass.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
