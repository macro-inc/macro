---
pr: 9603
title: "fix(connectors): one failed poll no longer ends a connect on a page"
date: 2026-11-24
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/connectors/connect.test.ts"
  - "apps/web/src/lib/queries/connectors/connect.ts"
severity: user-facing
source: enriched
---

# fix(connectors): one failed poll no longer ends a connect on a page

[#9603](https://github.com/macro-inc/macro/pull/9603), merged 2026-11-24.

## Symptom

A brief network interruption could report that an account connection had failed and leave its tab open even though consent succeeded.

## Root cause

`pollCompletion` aborted on the first unexpected request failure, and the opener could not close a tab after navigation severed their connection.

## Fix

`connect.ts` continues polling after transient failures and performs up to three retries after the tab closes. On completion or expiry it navigates any open tab to the callback that can close itself.

## How it was found

A four-second network cut during a development connection reproduced the failed poll, false toast, and open tab.

## Prevention

`apps/web/src/lib/queries/connectors/connect.test.ts` covers temporary failures and callback navigation at the deadline.

## Prior art

None found.
