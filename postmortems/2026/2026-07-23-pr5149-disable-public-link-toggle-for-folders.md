---
pr: 5149
title: "fix(sharing): disable public link toggle for folders"
date: 2026-07-23
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: backfilled
---

# fix(sharing): disable public link toggle for folders

[#5149](https://github.com/macro-inc/macro/pull/5149), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Temporarily hides the "enable public link" control in the share UI for folders (projects), since unauthed viewers can't yet use a public folder link. Gates the shared `ShareModal` (both the in-block TopBar popover and the soup-row share modal). Existing public access is untouched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
