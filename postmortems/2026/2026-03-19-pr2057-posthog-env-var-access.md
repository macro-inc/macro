---
pr: 2057
title: "fix: posthog env var access"
date: 2026-03-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
severity: user-facing
source: enriched
---

# fix: posthog env var access

[#2057](https://github.com/macro-inc/macro/pull/2057), merged 2026-03-19.

## Symptom

_not recorded_

## Root cause

`PosthogProvider` read the analytics key from `import.meta.env.VITE_POSTHOG_KEY`.

## Fix

`posthog.tsx` reads `VITE_POSTHOG_API_KEY` instead. The provider uses that value as its analytics configuration key.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
