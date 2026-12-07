---
pr: 5772
title: "fix(web): retry user name/avatar fetch after a failed batch request"
date: 2026-09-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/signal/profilePicture.ts"
  - "apps/web/src/lib/core/user/displayName.ts"
severity: user-facing
source: enriched
---

# fix(web): retry user name/avatar fetch after a failed batch request

[#5772](https://github.com/macro-inc/macro/pull/5772), merged 2026-09-01.

## Symptom

After leaving the app open, users could see email addresses instead of display names and missing profile pictures until refreshing.

## Root cause

A failed batch returned an empty array, leaving entries in `displayName.ts` and `profilePicture.ts` marked loading. The expiration check excluded loading entries.

## Fix

Both fetchers return a nonloading entry with an expired timestamp for each requested ID after a failure. The next access can retry the lookup.

## How it was found

Users reported missing names and pictures that returned after refresh.

## Prevention

No new regression test added.

## Prior art

- [#5471](https://github.com/macro-inc/macro/pull/5471): addressed stale display names in the same name lookup path.
