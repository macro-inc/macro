---
pr: 6543
title: "fix(web): preserve channel previews across notification cache updates"
date: 2026-09-17
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.test.tsx"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(web): preserve channel previews across notification cache updates

[#6543](https://github.com/macro-inc/macro/pull/6543), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a bug where gql cache updates were causing channel navigations. Channel navigations are now only performed by user actions

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/PreviewPanel.test.tsx`

## Prior art

_not recorded_
