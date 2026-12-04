---
pr: 8679
title: "fix(settings): keep the Settings sheet open when Connect email is cancelled"
date: 2026-10-23
area: "settings"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/settings/Email.tsx"
severity: user-facing
source: enriched
---

# fix(settings): keep the Settings sheet open when Connect email is cancelled

[#8679](https://github.com/macro-inc/macro/pull/8679), merged 2026-10-23.

## Symptom

On mobile, canceling the Connect email sheet or pressing Back could close Settings too.

## Root cause

The app-root inbox dialog was mounted outside the Settings sheet's owner and had a separate dismiss stack.

## Fix

`settings/Email.tsx` uses the owner-aware add-inbox flow so the chooser participates in the Settings sheet's dismiss stack. It guards duplicate opens without disabling the opener and losing focus.

## How it was found

_not recorded_

## Prevention

`.agents/rules/web/mobile.md` requires mounting nested sheets under the existing sheet owner.

## Prior art

None found.
