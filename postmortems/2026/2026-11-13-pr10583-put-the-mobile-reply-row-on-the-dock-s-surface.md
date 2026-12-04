---
pr: 10583
title: "fix(email): put the mobile reply row on the dock's surface"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/views/bottom-reply-buttons.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): put the mobile reply row on the dock's surface

[#10583](https://github.com/macro-inc/macro/pull/10583), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

On phones and tablets, the floating email action row (Reply, Forward,
previous/next email, Mark done) didn't match the mobile dock beneath it, and
the previous/next arrows turned see-through at the first or last email.

Task: https://macro.com/app/task/01a1d0c2-28b5-7e87-8a9d-269eaeb5aace

## Fix

The row was the shared secondary `Button` with the dock's colour copied on top
(`touch:island touch:bg-chrome`). Two things went wrong:

- **Transparency:** `Button` dims a disabled action with `disabled:opacity-45`
  on the whole element. Here that element was the island itself, so an
  unavailable arrow dropped its surface to 45% opacity and the thread showed
  through. Dimming disabled Buttons stays as it is everywhere else; this row
  no longer uses `Button`.
- **Surface mismatch:** the secondary recipe's raised finish adds `touch:glass`
  after `island`, overriding the island's glass. In light mode that replaced
  the island's soft cast shadow (`0 4px 20px 8px`, 7%) with glass's contact
  shadow (`0 14px 32px -22px`), whose negative spread hides nearly all of it,
  so the pills had almost no shadow beside the dock; they also gained a
  backdrop blur the dock doesn't have. In dark mode the pills had a 6px blur
  and 1.25 saturation where the dock has 18px and 1.5, and the rim differed. Only the fill matched, because it was copied. The
  recipe's 4%-alpha dark fill with `transition-colors` could also show
  through while colours settled.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
