---
pr: 2928
title: "fix: missing document color"
date: 2026-04-28
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix: missing document color

[#2928](https://github.com/macro-inc/macro/pull/2928), merged 2026-04-28.

## Symptom

The document color token was missing from the app stylesheet.

## Root cause

The `--color-note` declaration lacked a terminating semicolon, so the following declaration was parsed with it.

## Fix

`js/app/packages/app/index.css` adds the terminator. The note color and the following color declaration can parse independently.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
