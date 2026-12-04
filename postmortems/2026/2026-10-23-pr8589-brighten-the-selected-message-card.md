---
pr: 8589
title: "fix(email): brighten the selected message card"
date: 2026-10-23
area: "email"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/marketing/components/email/frozen/MessageCard.tsx"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): brighten the selected message card

[#8589](https://github.com/macro-inc/macro/pull/8589), merged 2026-10-23.

## Symptom

A selected email message card was hard to distinguish in a desktop thread.

## Root cause

Selection in `email-message/components/message-card.tsx` raised the card's stacking order without changing its fill.

## Fix

Add a two-percent ink overlay to selected desktop cards. Apply the same treatment in the frozen marketing card and document it in the email guide.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
