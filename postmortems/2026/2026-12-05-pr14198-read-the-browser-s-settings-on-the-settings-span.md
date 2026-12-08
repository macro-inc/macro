---
pr: 14198
title: "fix(teammate): read the browser's settings on the settings span"
date: 2026-12-05
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/browser/context.ts"
  - "packages/teammate/behavior/capabilities/settings/context.ts"
  - "packages/teammate/behavior/capabilities/settings/test/settings.test.ts"
  - "postmortems/2026/2026-12-05-pr14198-read-the-browser-s-settings-on-the-settings-span.md"
severity: internal
source: written
---

# fix(teammate): read the browser's settings on the settings span

[#14198](https://github.com/macro-inc/macro/pull/14198).

## Symptom

An invalid hand edit of `typingKeyDelayMs` in `config/behavior.json` put the browser's key delay back to its default, and the browser's trace had no `agent.settings.behavior_read` span saying so, unlike chat, mail and calls.

## Root cause

`browser/context.ts` built its own settings ports with `behaviorSettingsPorts`, so its reads skipped `tracedBehaviorSettings`, which only the settings context applied.

## Fix

`settings/context.ts` exports `checkoutBehaviorSettings(base)`, the checkout's ports wrapped in `tracedBehaviorSettings`; the settings context and the browser both use it.

## How it was found

Code reading (a TypeScript slop audit of the teammate runtime); #13901's postmortem had left the browser for a follow-up.

## Prevention

One constructor for the checkout's settings ports, and `settings/test/settings.test.ts` pins that its read runs on `agent.settings.behavior_read`.

## Prior art

- [#13901](https://github.com/macro-inc/macro/pull/13901) added the traced settings read and left the browser's own ports untraced: this fix finishes it.
- [#13990](https://github.com/macro-inc/macro/pull/13990): calls and settings each had their own voice read and drifted; one shared reader fixed it. Same lesson: share the reader, don't build a second one.
- [#13903](https://github.com/macro-inc/macro/pull/13903): fixed one reader of the voice and left the other for later, the same fix-one-leave-one pattern.
