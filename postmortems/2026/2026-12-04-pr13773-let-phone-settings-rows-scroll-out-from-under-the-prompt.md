---
pr: 13773
title: "fix(calendar): let phone settings rows scroll out from under the prompt"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-parts.tsx"
  - "apps/web/src/features/calendar/browser-test/busy-calendars.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/busy-calendars.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/mobile-prompt-reach.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13773-let-phone-settings-rows-scroll-out-from-under-the-prompt.md"
severity: user-facing
source: written
---

# fix(calendar): let phone settings rows scroll out from under the prompt

[#13773](https://github.com/macro-inc/macro/pull/13773), merged 2026-12-04.

## Symptom

On a phone, while the Enable notifications prompt showed, it covered the last two rows of Calendar settings → Busy calendars for a person with three connected accounts. The page fit the screen, so it could not scroll those rows into view, and a tap on them hit the prompt.

## Root cause

The settings pages' scroll area ended its padding at the dock (`--mobile-content-inset-bottom` + 2rem). Persistent prompts sit in their own stack above the dock, roughly 150px higher, and nothing told a page how far up they reached. A short page therefore had no room to scroll its last rows above the prompt. Grouping the Busy list by account (#13760) added three headings and pushed its last rows into the prompt's area.

## Fix

`ToastRegion` keeps `mobilePromptReach`, how far above the dock the phone's persistent prompts reach, or 0 while none shows. It takes the value once the prompt and transient stacks stop resizing, so it changes once per show or hide and never restyles anything per animation frame. `CalendarSettingsScroll`, the scroll area of the Settings page and its Busy calendars page, ends at whichever reaches higher, the dock or the prompt plus 1rem.

An earlier draft published the reach as a custom property on `<html>`. Review caught that this restyles the whole page on every frame of a toast's animation, so it was replaced before merge.

## How it was found

A dev walk of the grouped Busy calendars list on a phone-sized screen, with the prompt showing.

## Prevention

The Busy calendars browser suite's `?prompt` scenario puts the real `ToastRegion` and a persistent prompt over three accounts, with a dock-sized inset. It checks three things:

- With the list scrolled to its end, the last row sits above the prompt. Without the fix it ends 136.5px under it.
- A tap on that row saves it.
- After Not now, the padding falls back to the dock's.

`.agents/rules/web/mobile.md` says when a phone page should read `mobilePromptReach`, and to keep it off `<html>`.

## Prior art

- [#8718](https://github.com/macro-inc/macro/pull/8718) and [#8707](https://github.com/macro-inc/macro/pull/8707) hid the prompt over views marked `data-holds-prompts`. #8840 later removed the CSS rule behind that marker, so it no longer hides anything, and a settings page needs room instead.
- [#9265](https://github.com/macro-inc/macro/pull/9265) split the phone stacks, put prompts under sheets and lifted them over the transient notice. The reach includes that lift.
- [#4479](https://github.com/macro-inc/macro/pull/4479) and [#10935](https://github.com/macro-inc/macro/pull/10935) padded content by the dock inset only. That leaves the same gap for anything floating above the dock.
- [#11537](https://github.com/macro-inc/macro/pull/11537): a custom property on `<html>` that follows toast geometry restyles every element in each frame, which is why the reach is a settled signal.
