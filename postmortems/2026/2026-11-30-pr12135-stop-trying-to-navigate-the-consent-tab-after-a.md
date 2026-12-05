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
source: enriched
---

# fix(connectors): stop trying to navigate the consent tab after a connect

[#12135](https://github.com/macro-inc/macro/pull/12135), merged 2026-11-30.

## Symptom

A completed integration could show a failure toast, and a timed-out cross-origin consent tab could stay open.

## Root cause

`finishTab` tried to navigate the consent tab after `reserveOauthPopup` had severed its opener. In Chromium that cross-origin write could throw after the server finished connecting.

## Fix

`connect.ts` drops the attempted tab navigation. The provider redirect can still close the tab through the callback page when consent completes.

## How it was found

A Chromium prod check showed the blocked navigation, and a two-origin local reproduction confirmed the thrown security error.

## Prevention

`apps/web/src/lib/queries/connectors/connect.test.ts` updates completion coverage.

## Prior art

- [#12104](https://github.com/macro-inc/macro/pull/12104): Added the consent-tab retirement attempt.
