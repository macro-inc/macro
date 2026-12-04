---
pr: 11171
title: "fix(routines): give every knob editor explicit Clear and Save"
date: 2026-11-18
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/components/routine-step-knobs.test.tsx"
  - "apps/web/src/features/routines/components/routine-step-knobs.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(routines): give every knob editor explicit Clear and Save

[#11171](https://github.com/macro-inc/macro/pull/11171), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A number knob saved on Enter and had no buttons at all, a text knob also saved on Enter, and a choice saved the moment an option was picked. A stray Enter or tap applied a value the owner hadn't finished choosing, and nothing let them empty a value on purpose.

## Fix

- Every knob except on/off opens one editor: its field (a choice's options as radios, a number's field with − and +, text, or the question AI is asked), then **Clear**, **Cancel** and **Save**.
- Only **Save** applies the draft. Enter does nothing (there is no form to submit; in the question's textarea it is a newline). **Cancel**, Escape or a click away drop the draft, and the next opening starts from the saved value.
- **Clear** empties the draft and keeps focus in the field. A kind that can't be empty (choice, number, question) keeps **Save** disabled, with its reason, until a value is entered.
- A choice opens with focus on the picked option. Its rows are 44px on touch.
- The editor stays a popover on touch, as the trigger's scope picker does. A sheet on phones would need a device switch, which FE-70 allows only in a split view's entry, and the routine page isn't split yet.
- The agent guide's knob paragraph is updated.

Stacked on #11170 (empty knob state), which changes the same component.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/components/routine-step-knobs.test.tsx`

## Prior art

_not recorded_
