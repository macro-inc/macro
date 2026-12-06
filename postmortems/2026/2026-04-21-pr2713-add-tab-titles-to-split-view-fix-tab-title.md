---
pr: 2713
title: "fix(layout): add tab titles to split view, fix tab title reconcile bug"
date: 2026-04-21
area: "layout"
crates: []
paths:
  - "infra/stacks/web-app/appRouteLambda/index.mjs"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix(layout): add tab titles to split view, fix tab title reconcile bug

[#2713](https://github.com/macro-inc/macro/pull/2713), merged 2026-04-21.

## Symptom

Split-view tab titles could be missing or stale after reconciliation.

## Root cause

Soup views did not register their display name on the split handle, and `layoutManager.ts` could retain an obsolete name for a replaced split.

## Fix

`soup-view.tsx` sets the split display name and `layoutManager.ts` clears the superseded name during reconciliation. The app-route Lambda marks the server-rendered title for the client and escapes the document title as HTML text.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#171](https://github.com/macro-inc/macro/pull/171): Addressed an earlier split-layout reconciliation issue.
