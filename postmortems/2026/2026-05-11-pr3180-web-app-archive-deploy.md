---
pr: 3180
title: "fix web app archive deploy"
date: 2026-05-11
area: "unknown"
crates: []
paths:
  - "infra/stacks/web-app/index.ts"
severity: internal
source: backfilled
---

# fix web app archive deploy

[#3180](https://github.com/macro-inc/macro/pull/3180), merged 2026-05-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Currently the dev app deploy and the prod app deploy differ in the way the artifacts are uploaded. The prod deployment destroys the archive.zip file used for auto update, but the dev deploy does not.

This PR fixes the prod deploy so it doesn't destroy this file

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
