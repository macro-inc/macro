---
pr: 1770
title: "fix[mobile]: infinite canvas loading"
date: 2026-03-04
area: "unknown"
crates: []
paths:
  - "js/app/tauri/src-tauri/capabilities/default.json"
severity: user-facing
source: enriched
---

# fix[mobile]: infinite canvas loading

[#1770](https://github.com/macro-inc/macro/pull/1770), merged 2026-03-04.

## Symptom

The canvas could stay loading on mobile.

## Root cause

`tauri/src-tauri/capabilities/default.json` omitted the document storage endpoints from the allowlist.

## Fix

Added the development and production document storage origins to the default capability. Tauri permits requests to those origins.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
