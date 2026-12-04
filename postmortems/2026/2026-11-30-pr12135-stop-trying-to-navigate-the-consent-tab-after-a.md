---
pr: 12135
title: "fix(connectors): stop trying to navigate the consent tab after a connect"
date: 2026-11-30
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/connectors/connect.test.ts"
  - "apps/web/src/lib/queries/connectors/connect.ts"
severity: user-facing
source: backfilled
---

# fix(connectors): stop trying to navigate the consent tab after a connect

[#12135](https://github.com/macro-inc/macro/pull/12135), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

A prod E2E of https://github.com/macro-inc/macro/pull/9603 showed its tab-retiring claim doesn't hold, and the same write makes a finished connect report failure.

## Fix

Drop `finishTab`: `reserveOauthPopup` sets `opener = null`, so Chromium refuses to navigate or close the tab cross-origin from the app, and no script path can retire it without reopening that hole. The vendor's redirect to the self-closing callback page still retires it when consent finishes.

## How it was found

_not recorded_

## Prevention

`connect.test.ts`: the three tab tests now assert the tab is never navigated or closed; they fail on main's code (3 red) and pass with this change. A new test gives the tab Chromium's throwing setter and expects a connection made while it is still cross-origin to resolve `connected` and be recorded: red on main (SecurityError), green here (21/21). Web type-check clean. The other three claims of 9603 passed the same E2E and are unchanged.

## Prior art

_not recorded_
