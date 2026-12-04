---
pr: 2488
title: "fix[mobile]: better input focus handling"
date: 2026-04-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
  - "js/app/packages/channel/Channel/create-inline-input-keyboard-handler.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: better input focus handling

[#2488](https://github.com/macro-inc/macro/pull/2488), merged 2026-04-10.

## Symptom

On mobile, focusing an inline channel input could misalign it with the keyboard or make the main input disappear.

## Root cause

`useAppSquishHandlers` treated visual viewport growth as evidence that the virtual keyboard had closed. Mobile Safari could emit that resize during keyboard appearance.

## Fix

`js/app/packages/app/component/useAppSquishHandlers.ts` drops the viewport-growth reset and listens for focusout in the capture phase. `js/app/packages/channel/Channel/create-inline-input-keyboard-handler.ts` tracks the active input and uses keyboard height to scroll it above the keyboard.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1029](https://github.com/macro-inc/macro/pull/1029): Earlier fix to mobile keyboard layout in the app squish handler.
