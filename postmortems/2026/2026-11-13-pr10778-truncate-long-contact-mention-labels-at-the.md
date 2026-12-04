---
pr: 10778
title: "fix(channels): truncate long contact mention labels at the message width"
date: 2026-11-13
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): truncate long contact mention labels at the message width

[#10778](https://github.com/macro-inc/macro/pull/10778), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A contact mention chip (`<m-contact-mention>`, which agents write for people and companies) renders its label in one `inline-flex` box. That box is atomic, so the message's `wrap-break-word` can't break it. A long label (a contact with no name shows its email address) widened the message past its row, and the channel scrolled sideways. On a 390px phone the message was 220px wider than its row.

Task: https://macro.com/app/task/01a1cb96-0501-7f50-8cd2-e640faa23652

## Fix

- `ContactMention.tsx`: the chip's face is capped at the line's width, less the chip's padding. The label truncates with an ellipsis and the icon keeps its size. The height doesn't change, because truncation is pure CSS and nothing loads after mount.
- The hover card now wraps the full name and address (`min-w-0` and `wrap-anywhere`). Before, the card's `overflow-hidden` cut them off. On touch, tapping the chip opens the contact, which shows the address, as before.
- New backend-free regression, `decorator/browser-test/contact-mention.*`. It mounts the real channel message body (`Message/Content`) on desktop, in a 360px split and on a phone. It checks that the pane never scrolls sideways, the chip stays inside the message and truncates only where the line is too short, the message keeps its mounted height, and the hover card wraps the address. It fails without the fix: the pane overflows by about 200px.
- `apps/web/AGENTS.md` lists the regression.

These were checked in the real `Channel` over synthetic responses and already fit, so they are unchanged: CRM contact mentions (document mentions with an email label), user mentions, document mentions, PR mentions, long URLs and long unbroken words.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.tsx`

## Prior art

_not recorded_
