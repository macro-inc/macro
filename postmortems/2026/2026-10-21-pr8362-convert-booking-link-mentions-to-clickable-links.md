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
source: enriched
---

# fix(email): convert booking link mentions to clickable links in sent emails

[#8362](https://github.com/macro-inc/macro/pull/8362), merged 2026-10-21.

## Symptom

Booking link mentions looked correct in the composer but were unclickable in sent mail.

## Root cause

`BookingLinkMentionNode` exported spans, and outgoing HTML conversion handled document mentions without converting booking links.

## Fix

`convertBookingLinkMentionsToLinks.ts` turns booking-link spans into anchors while preserving their attributes. `prepare-email-body.ts` and `calendar-description.ts` run it before export.

## How it was found

_not recorded_

## Prevention

`prepare-email-body.test.ts` checks that sent HTML contains clickable anchors, and `convertBookingLinkMentionsToLinks.test.ts` covers the shared converter.

## Prior art

- [#6130](https://github.com/macro-inc/macro/pull/6130): Earlier support for mentions in calendar descriptions.
