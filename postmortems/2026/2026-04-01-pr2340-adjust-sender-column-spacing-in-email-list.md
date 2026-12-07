---
pr: 2340
title: "fix(email): adjust sender column spacing in email list"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(email): adjust sender column spacing in email list

[#2340](https://github.com/macro-inc/macro/pull/2340), merged 2026-04-01.

## Symptom

The wide email list left too much space between sender and subject, and long sender names truncated later than intended.

## Root cause

`WideLayout` used a 12rem sender column with no narrower inner text limit.

## Fix

`js/app/packages/entity/src/composed/ListEntity.tsx` reduces the fixed sender column to 10rem. It wraps `EmailIdentity` in an inner container with an 8rem truncation limit, preserving column alignment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2339](https://github.com/macro-inc/macro/pull/2339): Introduced the fixed-width sender column adjusted here.
