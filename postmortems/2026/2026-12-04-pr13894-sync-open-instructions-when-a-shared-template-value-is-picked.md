---
pr: 13894
title: "fix(routines): sync open instructions when a shared template value is picked"
date: 2026-12-04
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/views/routine-new.tsx"
  - "apps/web/src/features/routines/browser-test/templates.tsx"
  - "apps/web/src/features/routines/browser-test/templates.browser.e2e.ts"
  - "apps/web/AGENTS.md"
severity: user-facing
source: written
---

# fix(routines): sync open instructions when a shared template value is picked

[#13894](https://github.com/macro-inc/macro/pull/13894), merged 2026-12-04.

## Symptom

On a new routine from a shared template with a single Ask AI step, picking a
channel in the trigger filled the trigger and the missing list, but the open
Instructions editor kept its red "Missing channel" placeholder until a reload.
The saved draft was correct.

## Root cause

`change` in `routine-new.tsx` bumped the step editors' remount version from
inside the updater it passed to `createRoutineComposer.change`, which runs the
updater before `setDraft`. Solid ran the keyed `<Show>` in
`routine-sections.tsx` synchronously on that write, so `RoutineSteps` mounted
again on the old draft, and the editor, which reads its text only when it
mounts, kept the placeholder.

## Fix

Bump the version after `changeDraft` returns, once the draft holds the filled
text.

## How it was found

End-to-end check of #13436 on dev. The PR's fixture hid it: its stand-in
editor re-read its text reactively, and its test collapsed and reopened the
step, which remounts the editor.

## Prevention

The templates fixture's stand-in editor now reads its text once, like the real
editor, and has a single-agent variant (`?steps=agent`). A new test picks the
channel in the trigger with the instructions open and expects the placeholder
gone and the channel shown; it failed before the fix.

## Prior art

None found. The nearest postmortems, #13335 and #6986, are keyed remounts
with a different cause (an unstable key, a missing key), not a key bumped
before the state it reads was written.
