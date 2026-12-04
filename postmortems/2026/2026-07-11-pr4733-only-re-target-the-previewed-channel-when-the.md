---
pr: 4733
title: "fix(preview): only re-target the previewed channel when the selection changes"
date: 2026-07-11
area: "preview"
crates: []
paths:
  - "js/app/packages/app/component/PreviewPanel.tsx"
severity: user-facing
source: backfilled
---

# fix(preview): only re-target the previewed channel when the selection changes

[#4733](https://github.com/macro-inc/macro/pull/4733), merged 2026-07-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The preview panel's navigation effect tracked the live selected entity object and its `notifications()` accessor, so unrelated notification churn (e.g. opening an email in another split) re-ran it and re-targeted the previewed channel at a message the user had already dismissed. Key the effect on the selected entity's id via an equality-gated memo — `on` untracks the navigation body, and same-row re-activation is already handled imperatively by the soup click path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
