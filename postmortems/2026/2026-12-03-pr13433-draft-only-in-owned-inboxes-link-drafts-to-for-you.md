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
source: backfilled
---

# fix(suggestions): draft only in owned inboxes, link drafts to For you

[#13433](https://github.com/macro-inc/macro/pull/13433), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The overnight suggestions session writes a reply draft, then attaches it to its suggestion. Attaching accepts only a draft in an inbox the person owns, but the session's own check counted every inbox the person can reach (`macro.email.links()`), including another Macro account they connected. In those inboxes it wrote drafts that `attachDraft` refused. They stayed in Mail with nothing saying Macro wrote them, and the suggestion never pointed at them.

## Fix

- **One owner rule.** `is_own_inbox` in the email domain's link model is what makes an inbox the caller's own. The catalog's `authorize`, its listing and the suggestions draft lookup (`email_draft`) all use it.
- **The listing says whether an inbox is the caller's own.** `GET /email/links` returns `is_own` for each inbox, from the catalog's `InboxAccess`. The SDK reads it as `Link.isOwn()`.
- **The brief checks before writing.** It writes a draft only when `isOwn()` on `thread.link()` is true, so a session never writes a draft it can't attach. The check sits in the brief, not in a refusal at write time, because the draft goes through the plain email API, which can't tell a suggestions session from the person. `attachDraft`'s refusal message now names `isOwn()` too.
- **The draft footer links to its suggestion.** In the thread, the footer under a Macro-written reply draft makes "Drafted by Macro" a button (tooltip "Open in For you") that opens For you with that suggestion shown first (`forYou.suggestion`), on Done once it is done, since Today lists only what still waits or runs.
- **For you scrolls to a linked suggestion that is already on screen.** Before, a link only scrolled a row that was being created. When For you was already open in another split, the link reused that split but didn't scroll.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/signatures/services.ts`
- `apps/web/src/features/suggestions/browser-test/fixture.tsx`
- `apps/web/src/features/suggestions/browser-test/for-you.browser.e2e.ts`
- `apps/web/src/features/suggestions/core/suggestion.test.ts`
- `apps/web/src/features/suggestions/suggestion-actions.test.ts`
- `apps/web/src/lib/queries/email/link-selection.test.tsx`
- `apps/web/tests/native/fixtures/bootstrap.ts`
- `crates/email_e2e/tests/state_delegation.rs`

## Prior art

_not recorded_
