---
pr: 2042
title: "fix(permissions): don't use auth check to block view permissions"
date: 2026-03-19
area: "permissions"
crates: []
paths:
  - "js/app/packages/core/signal/permissions.ts"
severity: user-facing
source: enriched
---

# fix(permissions): don't use auth check to block view permissions

[#2042](https://github.com/macro-inc/macro/pull/2042), merged 2026-03-19.

## Symptom

An unauthenticated viewer could open a document but see an incorrect split label.

## Root cause

`useGetPermissions` returned early for unauthenticated viewers, before it could infer view access from an available file.

## Fix

Remove the authentication guard from `useGetPermissions` in `permissions.ts`. Apply the authentication check in `usePermissionCan`, where it gates edit actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
