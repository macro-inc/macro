---
pr: 2339
title: "fix(email): use fixed width for sender column in email list"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(email): use fixed width for sender column in email list

[#2339](https://github.com/macro-inc/macro/pull/2339), merged 2026-04-01.

## Symptom

Sender names in the email list could truncate as the viewport narrowed.

## Root cause

`WideLayout` set the sender column width with `clamp(6rem,20%,16rem)`, which let the column shrink with the page.

## Fix

`ListEntity.tsx` sets the sender column to `12rem`. The subject and snippet columns take up the remaining width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
