---
pr: 3835
title: "fix(sidebar): Missing home shortcut"
date: 2026-06-08
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): Missing home shortcut

[#3835](https://github.com/macro-inc/macro/pull/3835), merged 2026-06-08.

## Symptom

The Home keyboard shortcut could be missing after a feature flag changed the sidebar links.

## Root cause

`registerSidebarHotkeys` captured an array of links when it registered the shortcuts.

## Fix

`sidebar.tsx` supplies the links as a reactive accessor and registers the navigation shortcuts in an effect. The set of recognized keys also reads the current links.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
