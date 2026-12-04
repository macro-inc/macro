---
pr: 1058
title: "fix(sfs): do not allow xss for files"
date: 2026-01-17
area: "sfs"
crates: []
paths:
  - "infra/stacks/static-file-service/distribution.ts"
severity: internal
source: enriched
---

# fix(sfs): do not allow xss for files

[#1058](https://github.com/macro-inc/macro/pull/1058), merged 2026-01-17.

## Symptom

_not recorded_

## Root cause

The static file distribution lacked the restrictive Content Security Policy added by this fix.

## Fix

`StaticFileCloudFront` in `infra/stacks/static-file-service/distribution.ts` sets a policy that blocks resources by default and permits inline styles and data images. The distribution overrides the origin policy.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
