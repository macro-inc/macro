---
pr: 5434
title: "fix(recipient-selector): fix nits for recip selector focus and layout"
date: 2026-08-05
area: "recipient-selector"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/compose/ComposeLayout.tsx"
  - "apps/web/src/features/block-email/component/compose/ComposeRecipients.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(recipient-selector): fix nits for recip selector focus and layout

[#5434](https://github.com/macro-inc/macro/pull/5434), merged 2026-08-05.

## Symptom

Email recipient controls could open a menu on focus, and Escape did not consistently dismiss it.

## Root cause

_not recorded_

## Fix

`ComposeRecipients.tsx` disables opening on focus. `RecipientSelector.tsx` adds the Escape dismissal option, which reply and compose inputs enable. `ComposeLayout.tsx` also adjusts the sender row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5026](https://github.com/macro-inc/macro/pull/5026): Addressed focus in the same recipient selector.
