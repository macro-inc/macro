---
pr: 13274
title: "fix(desktop): blame the connection on load errors only when offline"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/EntityLoadGate.test.tsx"
  - "apps/web/src/lib/core/component/EntityLoadGate.tsx"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/tests/email-e2e/states-thread-load.spec.ts"
severity: user-facing
source: enriched
---

# fix(desktop): blame the connection on load errors only when offline

[#13274](https://github.com/macro-inc/macro/pull/13274), merged 2026-12-03.

## Symptom

A Search view load error told users to check their internet connection even when the device was online and the server returned an error.

## Root cause

`LoadErrorPanel` used the same connectivity copy for every failure.

## Fix

Use native status or `onlineManager` in `EntityLoadGate.tsx` to choose offline guidance only when offline. Add localized copy for online load failures.

## How it was found

The PR body records the online load failure reproduced by the new test.

## Prevention

`EntityLoadGate.test.tsx` covers online and offline messages.

## Prior art

None found.
