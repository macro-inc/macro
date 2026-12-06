---
pr: 1818
title: "fix: mobile layout"
date: 2026-03-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix: mobile layout

[#1818](https://github.com/macro-inc/macro/pull/1818), merged 2026-03-06.

## Symptom

The mobile layout broke after sidebar changes.

## Root cause

_not recorded_

## Fix

The mobile layout rule in `js/app/packages/app/index.css` adds `overflow: hidden`. This clips content extending past that container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
