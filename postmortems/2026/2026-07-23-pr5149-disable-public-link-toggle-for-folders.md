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
source: enriched
---

# fix(sharing): disable public link toggle for folders

[#5149](https://github.com/macro-inc/macro/pull/5149), merged 2026-07-23.

## Symptom

The share UI offered to enable a public folder link even though signed-out users could not open it.

## Root cause

The sharing components did not treat `project` as a type where the public-link control was unavailable.

## Fix

`ShareButton.tsx` adds `project` to `isPublicLinkDisabledForItem`. Both the shared modal and mobile drawer hide the control for folders.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
