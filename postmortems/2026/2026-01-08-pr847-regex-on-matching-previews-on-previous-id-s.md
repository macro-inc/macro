---
pr: 847
title: "fix(infra): regex on matching previews on previous id's"
date: 2026-01-08
area: "infra"
crates: []
paths:
  - "js/app/scripts/preview/get-or-create-id.ts"
severity: user-facing
source: enriched
---

# fix(infra): regex on matching previews on previous id's

[#847](https://github.com/macro-inc/macro/pull/847), merged 2026-01-08.

## Symptom

The preview script could extract an invalid existing preview ID from a PR comment.

## Root cause

The capture in `getExistingPreviewId` in `js/app/scripts/preview/get-or-create-id.ts` accepted arbitrary text before the preview domain suffix.

## Fix

Limit the capture to lowercase letters, numbers, and hyphens. The matcher now extracts a single preview hostname label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
