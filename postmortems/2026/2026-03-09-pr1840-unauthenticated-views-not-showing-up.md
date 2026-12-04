---
pr: 1840
title: "fix: unauthenticated views not showing up"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
severity: user-facing
source: backfilled
---

# fix: unauthenticated views not showing up

[#1840](https://github.com/macro-inc/macro/pull/1840), merged 2026-03-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Views like signup, login, and onboarding were not visible because of the added authenticated check in Layout. This check was necessary to allow certain filters to work on mount for the list views. This PR moves that check to a wrapper in the component registry

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
