---
pr: 13433
title: "fix(suggestions): draft only in owned inboxes, link drafts to For you"
date: 2026-12-03
area: "suggestions"
crates:
  - "email"
  - "email_e2e"
  - "email_service"
  - "models_email"
  - "sdk"
  - "suggestions"
  - "web"
paths:
  - "apps/web/src/features/settings/browser-test/signatures/services.ts"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "apps/web/src/features/suggestions/browser-test/fixture.tsx"
  - "apps/web/src/features/suggestions/browser-test/for-you.browser.e2e.ts"
  - "apps/web/src/features/suggestions/components/draft-origin-bar.tsx"
  - "apps/web/src/features/suggestions/core/suggestion.test.ts"
  - "apps/web/src/features/suggestions/core/suggestion.ts"
  - "apps/web/src/features/suggestions/draft-origin.tsx"
  - "apps/web/src/features/suggestions/suggestion-actions.test.ts"
  - "apps/web/src/features/suggestions/suggestion-actions.ts"
  - "apps/web/src/features/suggestions/views/for-you-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/suggestions.ts"
  - "apps/web/src/lib/queries/email/link-selection.test.tsx"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/link.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "crates/email/src/domain/mailbox/catalog.rs"
  - "crates/email/src/domain/mailbox/catalog/test.rs"
  - "crates/email/src/domain/models/link.rs"
  - "crates/email_e2e/tests/state_delegation.rs"
  - "crates/models_email/src/email/api/link.rs"
  - "crates/suggestions/AGENTS.md"
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/service.rs"
  - "crates/suggestions/src/outbound/email_drafts.rs"
  - "docs/agent-guide/home.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/src/entities/email/link.ts"
  - "services/email_service/src/api/email/links/list.rs"
severity: user-facing
source: enriched
---

# fix(suggestions): draft only in owned inboxes, link drafts to For you

[#13433](https://github.com/macro-inc/macro/pull/13433), merged 2026-12-03.

## Symptom

Overnight suggestions could write reply drafts that never appeared in the suggestion and had no origin label in Mail.

## Root cause

The drafting session considered every reachable inbox eligible, while attaching a draft required an inbox the user owned.

## Fix

The email domain shares `is_own_inbox` across authorization, listing, and suggestion draft lookup. The catalog exposes this decision for the SDK and drafting session, and `draft-origin-bar.tsx` links eligible drafts back to their suggestion.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/mailbox/catalog/test.rs` and `crates/email_e2e/tests/state_delegation.rs` cover inbox ownership. The suggestions browser and action tests cover navigation from the draft.

## Prior art

None found.
