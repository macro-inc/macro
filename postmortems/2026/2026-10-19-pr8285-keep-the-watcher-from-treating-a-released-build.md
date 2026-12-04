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
source: backfilled
---

# fix(ios): keep the watcher from treating a released build as drifted

[#8285](https://github.com/macro-inc/macro/pull/8285), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

`ios-app-store.mjs withdraw --unless-tree` only applied the native-tree comparison to an in-flight version. Once Apple released a version, the live-version branch emitted `live=` for any build stamped with the PR number, regardless of the tree. The **iOS Release Watch** reads that output as "native code was pushed after approval": it removed the `ios-update` label, posted the 🚨 "build is live with native code this PR no longer matches" comment, and returned before the step that re-runs the gate.

That is what happened to #8114 on Oct 17 after 2.0.10 (189) went live. Its native tree never changed; the watcher log shows "PR #8114's version 2.0.10 (189) is already live on the App Store" followed by "stale submission handled; label removed".

## Fix

The live-version branch of `withdraw` honours `--unless-tree` as well: when the build's stamp matches the PR's native tree it logs that and emits nothing, so the watcher falls through to the live check and re-runs the `iOS Native Check` as designed. A genuinely mismatched tree still emits `live=` and triggers the loud warning.

Verified against App Store Connect with the watcher's exact command for #8114: the real tree yields `withdrawn=false` only; a wrong tree yields `withdrawn=false` plus `live=2.0.10 (189)`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
