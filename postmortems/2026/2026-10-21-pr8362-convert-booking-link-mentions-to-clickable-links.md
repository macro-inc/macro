---
pr: 8362
title: "fix(email): convert booking link mentions to clickable links in sent emails"
date: 2026-10-21
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/calendar-description.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertBookingLinkMentionsToLinks.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertBookingLinkMentionsToLinks.ts"
severity: user-facing
source: backfilled
---

# fix(email): convert booking link mentions to clickable links in sent emails

[#8362](https://github.com/macro-inc/macro/pull/8362), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The `BookingLinkMentionNode` exports a `<span>` element with data attributes when the email body is serialized via `exportDOM()`. Unlike document mentions which had `convertDocumentMentionsToLinks` to convert their spans to `<a>` tags before sending, there was no equivalent conversion for booking link mentions.

## Fix

Booking link mentions rendered correctly in the email compose editor but were sent as plain text spans in Gmail. Recipients could see the booking link label text but couldn't click it to open the booking page.

## How it was found

_not recorded_

## Prevention

- All existing tests pass
- New test verifies booking link spans are converted to anchor tags with correct `href` and text content
- TypeScript type-check passes
- Lint/format checks pass


<div><a href="https://cursor.com/agents/bc-64d8eaf5-8a02-4599-9121-fffe21294a31?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-64d8eaf5-8a02-4599-9121-fffe21294a31&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
