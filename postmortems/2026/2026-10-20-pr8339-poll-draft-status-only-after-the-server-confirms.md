---
pr: 8339
title: "fix(email-compose): poll draft status only after the server confirms it"
date: 2026-10-20
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
severity: user-facing
source: enriched
---

# fix(email-compose): poll draft status only after the server confirms it

[#8339](https://github.com/macro-inc/macro/pull/8339), merged 2026-10-20.

## Symptom

The standalone composer could stop tracking a draft's provider operation status after an initial HTTP 404.

## Root cause

The operation query received a client-minted ID before the draft row existed. Its first miss stopped polling, and confirmation did not change the query key.

## Fix

Pass an ID to the operation source only when `session.serverConfirmed()` is true in `email-composer.ts`. This matches the reply composer's gating.

## How it was found

Development email-service logs contained operation status misses shortly after the client minted the draft IDs.

## Prevention

Add server-confirmation scenarios for reply and compose in `draft-session-scenarios.test.ts`.

## Prior art

None found.
