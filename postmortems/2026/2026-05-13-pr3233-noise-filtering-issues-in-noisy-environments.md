---
pr: 3233
title: "fix(call): noise filtering issues in noisy environments"
date: 2026-05-13
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsPanelSmallRow.tsx"
severity: user-facing
source: enriched
---

# fix(call): noise filtering issues in noisy environments

[#3233](https://github.com/macro-inc/macro/pull/3233), merged 2026-05-13.

## Symptom

Call microphone audio could carry background artifacts in noisy environments.

## Root cause

The previous capture options always enabled automatic gain control, which could amplify
residual noise, and enabled browser suppression and isolation from the same boolean used
for suppression.

## Fix

`js/app/packages/channel/Call/CallContext.tsx` separates off, browser, and Krisp modes,
disables automatic gain control, and falls back to browser processing when Krisp is
unavailable. Both call control layouts expose the processing mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2553](https://github.com/macro-inc/macro/pull/2553): Also adjusts noise-suppression behavior when microphone state changes.
- [#2586](https://github.com/macro-inc/macro/pull/2586): Also changes the call noise filter.
- [#2918](https://github.com/macro-inc/macro/pull/2918): Also changes microphone suppression in calls.
