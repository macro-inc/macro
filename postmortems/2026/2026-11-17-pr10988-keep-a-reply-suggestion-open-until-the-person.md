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
source: enriched
---

# fix(suggestions): keep a reply suggestion open until the person replies

[#10988](https://github.com/macro-inc/macro/pull/10988), merged 2026-11-17.

## Symptom

Opening a reply suggestion moved it to Done before an email reply had been sent.

## Root cause

The suggestion acceptance transition treated opening a thread or draft as completion.

## Fix

Keep accepted reply suggestions open and complete them when the resolution consumer sees the owner's sent reply on the thread. Reflect the server's open status in the feed.

## How it was found

_not recorded_

## Prevention

Updated `suggestions/src/domain/lifecycle/test.rs`, `domain/resolution/test.rs`, and `features/suggestions/primitives/feed.test.ts`.

## Prior art

None found.
