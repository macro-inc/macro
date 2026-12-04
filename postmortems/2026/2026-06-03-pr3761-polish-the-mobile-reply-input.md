---
pr: 3761
title: "fix(email): polish the mobile reply input"
date: 2026-06-03
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/FromInboxSelector.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(email): polish the mobile reply input

[#3761](https://github.com/macro-inc/macro/pull/3761), merged 2026-06-03.

## Symptom

In the mobile email reply composer, expanded recipient fields and CC/BCC controls
overflowed and collided with the reply button. The collapsed recipient editor was also
hard to use.

## Root cause

The expanded recipient block kept a full-width layout, and its flex rows could not
shrink. The recipient selector also hid its extra-recipient affordance when recipients
were already present.

## Fix

`js/app/packages/block-email/component/BaseInput.tsx` lets recipient rows shrink and
truncate, aligns their labels, and uses one collapsed edit button on mobile.
`FromInboxSelector.tsx` constrains the sender trigger, and
`js/app/packages/core/component/RecipientSelector.tsx` makes the extra-recipient
affordance visible on mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
