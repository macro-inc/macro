---
pr: 7884
title: "fix(web): stop display-name refetch loop after a failed batch"
date: 2026-10-11
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/user/displayName-failure.test.ts"
  - "apps/web/src/lib/core/user/displayName.ts"
severity: user-facing
source: enriched
---

# fix(web): stop display-name refetch loop after a failed batch

[#7884](https://github.com/macro-inc/macro/pull/7884), merged 2026-10-11.

## Symptom

A handful of long-lived tabs repeatedly sent display-name requests that returned HTTP 401.

## Root cause

`fetchDisplayNames` made failed results immediately expired by assigning `new Date(0)`. Reactive readers could queue another batch on the next read.

## Fix

Write failures with a timestamp that gives them a 30-second cache window in `displayName.ts`. Reactive lookups can show a fallback before the next retry.

## How it was found

Production traces showed repeated 401 responses on the name endpoint, including a tab issuing 60 requests per minute.

## Prevention

`apps/web/src/lib/core/user/displayName-failure.test.ts` exercises an unauthorized lookup in a reactive reader.

## Prior art

- [#5772](https://github.com/macro-inc/macro/pull/5772): It reenabled name and avatar retries after failed batches.
