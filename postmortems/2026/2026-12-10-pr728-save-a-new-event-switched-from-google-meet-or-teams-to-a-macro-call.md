---
pr: 728
title: "fix(calendar): save a new event switched from Google Meet or Teams to a Macro call"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "postmortems/2026/2026-12-10-pr728-save-a-new-event-switched-from-google-meet-or-teams-to-a-macro-call.md"
severity: user-facing
source: written
---

# fix(calendar): save a new event switched from Google Meet or Teams to a Macro call

[#728](https://github.com/macro-inc/macro-internal/pull/728).

## Symptom

A new event whose composer opened with Google Meet or Teams already chosen, then switched to a Macro call, was refused on save ("an event carries either a Macro call or provider conferencing, not both") and disappeared from the calendar when its optimistic copy rolled back.

## Root cause

The composer records the account's remembered call (or a reopened draft's) as the form's initial conference. `submitValues` sent `conference` whenever the choice differed from that initial value, so a new event leaving Meet or Teams for a Macro call sent `conference: "none"` next to `macroCall: true`. `create_event_with_macro_call` refuses any conference change alongside a Macro call. An edit switching a saved Meet event to a Macro call sent the same pair, which `update_event_with_macro_call` refuses the same way.

## Fix

A create sends `conference` only for a chosen provider: a new event has nothing to detach. An edit that adds a Macro call leaves `conference` out, since the call's write detaches the stored conference itself. The server rule is unchanged.

## How it was found

The GraphQL calendar rollout health check saw a production create refused by that rule; reading the composer's submit path showed the remembered call becoming the initial value.

## Prevention

Controller tests open a new event with Meet or Teams, both remembered and from a reopened draft, switch to a Macro call, and assert no `conference` is submitted. Editor tests assert the create request and the Meet-to-Macro edit patch carry `macroCall` without `conference`. All fail on the old code.

## Prior art

- #13834 added the remembered per-account call; its seed became the form's initial value, which made this reachable.
- #8187 moved the Macro call into the create request beside an optional `conference`, and added the server refusal.
- #10313 added switching an existing event to a Macro call (`update_event_with_macro_call`), with the same refusal.
- #12315 (2026-11-29 postmortem): conference rules must hold where the request is built, not only in the UI.
