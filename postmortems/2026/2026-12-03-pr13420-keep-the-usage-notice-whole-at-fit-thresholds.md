---
pr: 13420
title: "fix(ai): keep the usage notice whole at fit thresholds"
date: 2026-12-03
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/features/usage/components/chat-usage-notice.tsx"
severity: user-facing
source: backfilled
---

# fix(ai): keep the usage notice whole at fit thresholds

[#13420](https://github.com/macro-inc/macro/pull/13420), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7488 follow-up to #13382: review nits on the usage notice's one-line fit.

## Fix

A pixel of slack in the fit check (the resize observer only reports whole-pixel changes), the notice stretches to its parent so it can always measure room to grow back, and one screen-reader status carries the full sentence instead of announcing each change of form.

## How it was found

_not recorded_

## Prevention

The agents-view usage browser cases (`session-composer.browser.e2e.ts -g usage`, 12 cases on desktop, tablet and phone, including one line down to 160px) pass, and the web type check is clean. No visual change from #13382 at normal widths, so no new screenshots.

## Prior art

_not recorded_
