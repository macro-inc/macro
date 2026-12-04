---
pr: 1217
title: "fix: image upload on mobile"
date: 2026-01-27
area: "repo"
crates: []
paths:
  - "js/app/tauri/src-tauri/capabilities/default.json"
severity: user-facing
source: enriched
---

# fix: image upload on mobile

[#1217](https://github.com/macro-inc/macro/pull/1217), merged 2026-01-27.

## Symptom

Image upload failed on mobile.

## Root cause

`js/app/tauri/src-tauri/capabilities/default.json` omitted the static file storage hosts from its allowed URLs.

## Fix

The default capability adds both the development and production static storage hosts to the URL scope. The mobile upload can reach those hosts through the Tauri capability.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
