---
pr: 11943
title: "fix(mobile): mount the row press fixture on the current providers"
date: 2026-11-23
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/browser-test/row-press.tsx"
severity: internal
source: enriched
---

# fix(mobile): mount the row press fixture on the current providers

[#11943](https://github.com/macro-inc/macro/pull/11943), merged 2026-11-23.

## Symptom

Main's web type-check failed with a missing export, and tablet row-press browser cases timed out.

## Root cause

The fixture in `mobile/browser-test/row-press.tsx` still imported the removed `ChannelsContextProvider` and omitted the required project context.

## Fix

Mount the fixture under `ChannelDirectoryProvider` with an empty static directory. Supply `ProjectsProvider` data for the project rows.

## How it was found

Main CI reported TS2305, and the browser fixture reported that the projects provider was required.

## Prevention

`mobile/browser-test/row-press.tsx` now mounts the providers used by the existing row-press regression.

## Prior art

- [#11829](https://github.com/macro-inc/macro/pull/11829): Removed the old channel context provider.
- [#11713](https://github.com/macro-inc/macro/pull/11713): Made the project row depend on project context.
