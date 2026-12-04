---
pr: 10988
title: "fix(suggestions): keep a reply suggestion open until the person replies"
date: 2026-11-17
area: "suggestions"
crates:
  - "sdk"
  - "suggestions"
  - "web"
paths:
  - ".sqlx/query-de6bb3ccc1c0c6403109b72bed1a7d7e0ff6b28c76be036ff71b26a159f31bcb.json"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "apps/web/src/features/suggestions/browser-test/fixture.tsx"
  - "apps/web/src/features/suggestions/browser-test/for-you.browser.e2e.ts"
  - "apps/web/src/features/suggestions/primitives/feed.test.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "crates/suggestions/AGENTS.md"
  - "crates/suggestions/src/domain/lifecycle.rs"
  - "crates/suggestions/src/domain/lifecycle/test.rs"
  - "crates/suggestions/src/domain/model.rs"
  - "crates/suggestions/src/domain/ports.rs"
  - "crates/suggestions/src/domain/resolution.rs"
  - "crates/suggestions/src/domain/resolution/test.rs"
  - "crates/suggestions/src/domain/service.rs"
  - "crates/suggestions/src/domain/service/test.rs"
  - "crates/suggestions/src/domain/service/test/runs.rs"
  - "crates/suggestions/src/inbound/router.rs"
  - "crates/suggestions/src/outbound/pg_suggestion_repo.rs"
  - "crates/suggestions/src/outbound/pg_suggestion_repo/test/lifecycle.rs"
  - "packages/sdk/generated/scheduled-action/sdk.gen.ts"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
  - "packages/sdk/src/entities/suggestions/namespace.ts"
  - "packages/sdk/src/entities/suggestions/suggestion.ts"
severity: user-facing
source: backfilled
---

# fix(suggestions): keep a reply suggestion open until the person replies

[#10988](https://github.com/macro-inc/macro/pull/10988), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On the For you page, opening a reply suggestion (its thread or its drafted reply) made it done at once, so it moved to Done today before any reply was sent. A reply suggestion should stay open until the person actually replies on that email thread.

## Fix

```
before:  proposed --accept (open thread/draft)--> done
after:   proposed --accept (open thread/draft)--> accepted   (status still "open")
         proposed|accepted --answer (owner's reply on the thread)--> done
```

Opening a reply suggestion now only takes it on. The resolution consumer already sees the owner's reply (`email.message_sent` on the thread, which the suggestion's own draft fires when sent, or `message.posted`); instead of resolving the suggestion with `replied`, it now fires a new lifecycle event, `answer`, which moves it to `done`, so it shows under Done today. The web keeps showing the server's `status`; it has no logic change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/suggestions/browser-test/fixture.tsx`
- `apps/web/src/features/suggestions/browser-test/for-you.browser.e2e.ts`
- `apps/web/src/features/suggestions/primitives/feed.test.ts`

## Prior art

_not recorded_
