---
pr: 4621
title: "fix(settings): change github install app copy"
date: 2026-07-08
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/GitHub.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(settings): change github install app copy

[#4621](https://github.com/macro-inc/macro/pull/4621), merged 2026-07-08.

## Symptom

The GitHub integration action was labeled “Install app” on configuration screens.

## Root cause

Both settings surfaces used the installation copy for the app action.

## Fix

Change the button to “Configure app” in `js/app/packages/app/component/settings/GitHub.tsx` and `Team.tsx`. Both settings surfaces now use the same wording.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
