---
pr: 10605
title: "fix(marketing): tighten the Tasks introduction's opening line"
date: 2026-11-13
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/core/product-introductions.ts"
severity: user-facing
source: enriched
---

# fix(marketing): tighten the Tasks introduction's opening line

[#10605](https://github.com/macro-inc/macro/pull/10605), merged 2026-11-13.

## Symptom

The Tasks introduction's first sentence used a singular noun with a plural verb.

## Root cause

The copy in `apps/marketing/src/features/marketing/core/product-introductions.ts` used “task manager” for the category.

## Fix

Use the plural “task managers” in the opening line. Remove “main” from the same sentence.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
