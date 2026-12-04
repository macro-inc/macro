---
pr: 9604
title: "fix(email): show b on the composer's Create event and a quiet loading spinner"
date: 2026-11-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/MobileEventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-parts.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-state.ts"
  - "apps/web/src/features/email-compose/context/compose-hotkey-scope.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): show b on the composer's Create event and a quiet loading spinner

[#9604](https://github.com/macro-inc/macro/pull/9604), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Two follow-ups to #9534, both seen in dev:

- The standalone email composer's Create event button showed no shortcut. `b` was registered only on the open thread, so that composer had no binding to show.
- While the event extractor ran, the composer showed a "Reading the email for a time and place…" line above the form. The line pushed every field down while it showed and drew attention away from the form.

## Fix

- **`b` in the standalone composer.** `ComposeLayout` provides its hotkey scope to the toolbar through `ComposeHotkeyScope` (`email-compose/context/compose-hotkey-scope.ts`). The toolbar registers `b` (`TOKENS.email.createEvent`) there whenever the composer offers calendar events, and its tooltip shows `B`. The key fires while focus is outside the editor, as the thread's `b` does; typing `b` in the body still types. The AI draft composer reuses the toolbar but passes no `calendarEvents`, so it registers nothing.
- **Spinner beside the actions.** The event form takes a new `status` slot, rendered by `EventFormParts.Status`. On desktop it sits left of Cancel; in the phone sheet it sits left of Create event. `EventComposerSplit` shows the shared `Spinner` there while suggestions load, in place of the old status line. The actions are right-aligned and the spinner is shorter than the buttons, so it appears and disappears without moving anything. Its screen-reader label still says what is loading.

[Standalone composer tooltip with B](https://cursor.com/agents/bc-9b7f3e5a-7fdd-4581-bb37-8edaeb9bcf72/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fstandalone-tooltip-b.png)
[Spinner left of Cancel while suggestions load](https://cursor.com/agents/bc-9b7f3e5a-7fdd-4581-bb37-8edaeb9bcf72/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcomposer-spinner-beside-cancel.png)
[Suggestions applied, spinner gone, actions unmoved](https://cursor.com/agents/bc-9b7f3e5a-7fdd-4581-bb37-8edaeb9bcf72/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcomposer-spinner-done.png)

Macro agent session: https://macro.com/app/agent/01a1a770-7bd5-7556-b890-87cc94d2b419

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-9b7f3e5a-7fdd-4581-bb37-8edaeb9bcf72?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9b7f3e5a-7fdd-4581-bb37-8edaeb9bcf72&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx`

## Prior art

_not recorded_
