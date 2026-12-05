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
source: enriched
---

# fix(routines): give every knob editor explicit Clear and Save

[#11171](https://github.com/macro-inc/macro/pull/11171), merged 2026-11-18.

## Symptom

Editing a routine knob could save on an incidental Enter or option tap. There was no explicit way to clear the value.

## Root cause

Each knob kind wired its own immediate commit behavior in `routine-step-knobs.tsx` instead of staging an edit.

## Fix

Use a common popover with Clear, Cancel, and Save for the non-boolean editors. Commit only on Save and keep Save disabled for invalid empty drafts.

## How it was found

_not recorded_

## Prevention

Cover explicit save, clearing, and cancellation in `apps/web/src/features/routines/components/routine-step-knobs.test.tsx`.

## Prior art

None found.
