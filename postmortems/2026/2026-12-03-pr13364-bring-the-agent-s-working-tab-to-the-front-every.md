---
pr: 13364
title: "fix(teammate): bring the agent's working tab to the front every step"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): bring the agent's working tab to the front every step

[#13364](https://github.com/macro-inc/macro/pull/13364), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A teammate could work in a tab that sat behind Chrome's first tab. Its owner, watching the live screen, then saw only that first tab and could not watch or take over the page the agent was really on. On dev, a teammate said it was solving a CAPTCHA on a signup page while its screen showed only its first tab.

## Fix

- Every browser step, and every `withPage` attach, first brings the session's current tab to the front (`inTurn` in `session.ts`). Whatever left another tab in front, the next step shows the agent's tab. The browser capability's `DESIGN.md` states this rule.
- A real-Chromium test puts another tab in front of the agent's tab, runs one step, and checks that Chromium's most recently shown tab is the agent's. Headless Chromium reports every tab as visible, so the test reads `/json/list` instead. The test fails without the fix and passes with it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/browser/test/chromium.test.ts`

## Prior art

_not recorded_
