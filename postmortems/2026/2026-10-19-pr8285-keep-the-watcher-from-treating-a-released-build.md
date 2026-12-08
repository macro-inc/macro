---
pr: 8285
title: "fix(ios): keep the watcher from treating a released build as drifted"
date: 2026-10-19
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/scripts/ios-app-store.mjs"
severity: user-facing
source: enriched
---

# fix(ios): keep the watcher from treating a released build as drifted

[#8285](https://github.com/macro-inc/macro/pull/8285), merged 2026-10-19.

## Symptom

iOS Release Watch could remove the update label and warn about stale code after a matching build went live.

## Root cause

The live-version branch of `withdraw` in `apps/web/scripts/ios-app-store.mjs` emitted the drift signal without checking `--unless-tree`.

## Fix

Compare the build stamp with the PR's native tree for live builds too. A match lets the watcher continue to the live gate check.

## How it was found

Watcher logs showed it removing the label after confirming the build was live, despite the PR's native tree staying the same.

## Prevention

No new regression test added.

## Prior art

None found.
