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
source: backfilled
---

# fix(email): open the clicked email when clicking a sender

[#9555](https://github.com/macro-inc/macro/pull/9555), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Clicking a sender in Mail often did nothing ([task](https://macro.com/app/task/01a1a7c8-3d5d-7366-bda9-74f009dffbc1), MACRO-cFHm7zXahbBNdkevzDvB8). In the wide list, a row with two senders (a person and a GitHub notification bot) shows the sender's card on hover, and every click on that name was then lost.

The cause: opening or closing a hover card inserts or removes the portal's placeholder text node right beside the trigger. In a row with several senders, Solid reconciles that change by detaching and reinserting the sender's element. Pressing the sender closes its card, so the element left the DOM between `mousedown` and `mouseup`, and the browser dropped the click. A second problem showed up along the way: Solid delivers portaled events through the component tree, so a click anywhere on the card also opened the row underneath.

## Fix

- `HoverCard` keeps the portal's placeholder inside its own `display: contents` wrapper, so toggling the card never changes the trigger's siblings. The wrapper draws no box, but it is now always present after every hover-card trigger, so a trigger that was a container's last child no longer is. No current usage relies on that.
- `HoverCard` gets an opt-in `isolateClicks` prop that stops `click`, `mousedown` and `pointerdown` from leaving the card. Sender cards in Mail rows (including the `+N` card), the thread's sender cards, and user cards opened from avatars (`UserCardTrigger`) use it.
- Hover cards stay on sender names. Clicking the name, or anywhere else on the row, opens the email; clicking inside the card does not.
- `collapsed-message.tsx`: on touch only, the sender picture uses `pointer-events-none`, so a tap opens the message instead of the person card.
- A backend-free Playwright suite, `src/features/entity/browser-test/`, over the real `ListEntity` rows (reading pane and wide, each with two senders) and `EmailMessageView`. It hovers a sender until the card shows, clicks the card (nothing opens), then clicks the sender (its email opens). It also checks phone taps. With the wrapper removed, both list checks fail because the click is lost.
- Docs: `apps/web/AGENTS.md` ("Senders in email rows") and `docs/agent-guide/email.md`.



<div><a href="https://cursor.com/agents/bc-180671e7-00bc-40d3-b80c-6a23a387a497?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-180671e7-00bc-40d3-b80c-6a23a387a497&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/browser-test/participants.browser.e2e.ts`
- `apps/web/src/features/entity/browser-test/participants.html`
- `apps/web/src/features/entity/browser-test/participants.tsx`
- `apps/web/src/features/entity/browser-test/playwright.config.ts`

## Prior art

_not recorded_
