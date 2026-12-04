---
pr: 9555
title: "fix(email): open the clicked email when clicking a sender"
date: 2026-11-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-message/components/collapsed-message.tsx"
  - "apps/web/src/features/email-message/components/email-user-tooltip.tsx"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/entity/browser-test/participants.browser.e2e.ts"
  - "apps/web/src/features/entity/browser-test/participants.html"
  - "apps/web/src/features/entity/browser-test/participants.tsx"
  - "apps/web/src/features/entity/browser-test/playwright.config.ts"
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/UserCardTrigger.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): open the clicked email when clicking a sender

[#9555](https://github.com/macro-inc/macro/pull/9555), merged 2026-11-04.

## Symptom

Clicking a sender in a multi-sender Mail row could fail to open the email. Clicking inside its hover card could also open the row.

## Root cause

Opening or closing the hover card changed the trigger's siblings, allowing Solid to detach and reinsert the trigger between pointer events. Portal events also bubbled through the component tree to the row.

## Fix

Keep the portal placeholder inside a stable wrapper in `HoverCard.tsx`. Add opt-in click isolation for sender cards and `UserCardTrigger`.

## How it was found

The reported behavior reproduced on a wide Mail row with two senders.

## Prevention

Add sender and card interaction coverage in `features/entity/browser-test/participants.browser.e2e.ts`.

## Prior art

None found.
