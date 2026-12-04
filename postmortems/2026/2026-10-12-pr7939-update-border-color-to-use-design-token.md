---
pr: 7939
title: "fix(email-thread): update border color to use design token"
date: 2026-10-12
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/views/message-container.tsx"
severity: user-facing
source: enriched
---

# fix(email-thread): update border color to use design token

[#7939](https://github.com/macro-inc/macro/pull/7939), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

The inline reply divider in `features/email-thread/views/message-container.tsx` used an explicit ink opacity instead of the border color token.

## Fix

`MessageContainer` replaces the divider's `border-ink/20` class with `border-edge-frame`. The divider now inherits the theme's frame border color.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
