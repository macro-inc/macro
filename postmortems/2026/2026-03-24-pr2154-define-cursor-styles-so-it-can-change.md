---
pr: 2154
title: "fix(cursor): define cursor styles so it can change"
date: 2026-03-24
area: "cursor"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix(cursor): define cursor styles so it can change

[#2154](https://github.com/macro-inc/macro/pull/2154), merged 2026-03-24.

## Symptom

The cursor did not change when hovering over a resize gutter.

## Root cause

`app/index.css` lacked overridable cursor tokens for styles such as column and row resize.

## Fix

Defined cursor custom properties in `app/index.css`. The definitions include the directional resize styles used by gutters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
