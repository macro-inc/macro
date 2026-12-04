---
pr: 8792
title: "fix(email-compose): keep draft identity after a From switch or reload"
date: 2026-10-29
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/compose-host-adapter.ts"
  - "apps/web/src/features/email-compose/compose-route-draft.test.tsx"
  - "apps/web/src/features/email-compose/compose-route-draft.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/email-compose.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/composer.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep draft identity after a From switch or reload

[#8792](https://github.com/macro-inc/macro/pull/8792), merged 2026-10-29.

## Symptom

Switching From on a saved draft could make later saves fail or leave the pane on a missing thread. Reloading a new composer could also lose the draft.

## Root cause

The composer kept the source draft's revision and route after the server created the destination draft. New drafts also lacked a route ID.

## Fix

After a committed move, adopt the destination draft and reset the local revision and old copy. Update the compose or thread route to retain the new identity across refresh.

## How it was found

_not recorded_

## Prevention

Added transfer and reload coverage in `draft-transfer-identity.test.ts` and `compose-route-draft.test.tsx`.

## Prior art

None found.
