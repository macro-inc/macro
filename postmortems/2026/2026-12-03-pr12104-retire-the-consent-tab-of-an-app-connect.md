---
pr: 12104
title: "fix(connectors): retire the consent tab of an app connect"
date: 2026-12-03
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/pipedream/oauth-popup.test.ts"
  - "apps/web/src/lib/core/pipedream/oauth-popup.ts"
  - "apps/web/src/lib/queries/connectors/connect.test.ts"
  - "apps/web/src/lib/queries/connectors/connect.ts"
severity: user-facing
source: backfilled
---

# fix(connectors): retire the consent tab of an app connect

[#12104](https://github.com/macro-inc/macro/pull/12104), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-6638: https://macro.com/app/task/01a21051-fb1c-7978-b766-124d1919aa3f

## Fix

`reserveOauthPopup` takes `keepOpener`, and `connectConnector` passes it for catalog apps (`app/` keys), so `finishTab` can still send the tab on the vendor's page to the self-closing callback; servers added by URL keep a cut-off tab, since they pick their own authorization page. `finishTab` swallows the browser's refusal, which used to throw out of the connect.

## How it was found

_not recorded_

## Prevention

New tests in `connect.test.ts` and `oauth-popup.test.ts` fail on main and pass here: the tab keeps its opener for an app and not for a server, and a refused navigation still records the connection or ends quietly at the deadline. All 35 connector and popup tests pass, `just check` and the web type-check pass. Not run against a real vendor's consent page; the Chromium check above covers the browser rule that decides it.

## Prior art

_not recorded_
