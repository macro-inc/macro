---
pr: 8542
title: "fix(connector-import): record outcome and app slug on mcp.authorize span"
date: 2026-10-22
area: "connector-import"
crates:
  - "web"
paths:
  - "apps/web/src/features/connector-import/connector-import-dialog.tsx"
severity: user-facing
source: enriched
---

# fix(connector-import): record outcome and app slug on mcp.authorize span

[#8542](https://github.com/macro-inc/macro/pull/8542), merged 2026-10-22.

## Symptom

Native connector authorization traces lacked the app identifier and a recorded start outcome.

## Root cause

`connectNative` did not receive the app slug or record the outcome on `mcp.authorize` when the OAuth tab opened.

## Fix

`connector-import-dialog.tsx` passes `appSlug` to the native connector flow and records it on the span. It sets `connector.outcome` to `started` after opening the authorization tab.

## How it was found

Automated review identified the missing span outcome on #8511.

## Prevention

No new regression test added.

## Prior art

- [#8511](https://github.com/macro-inc/macro/pull/8511): Added the authorization span this patch completes.
