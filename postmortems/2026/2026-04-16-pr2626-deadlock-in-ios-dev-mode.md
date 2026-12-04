---
pr: 2626
title: "fix deadlock in ios dev mode"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/AGENTS.md"
  - "js/app/packages/core/heic/service.ts"
severity: user-facing
source: backfilled
---

# fix deadlock in ios dev mode

[#2626](https://github.com/macro-inc/macro/pull/2626), merged 2026-04-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a longstanding issue with safari dev tools in the ios simulator not attaching due to a deadlock that is caused by a webkit bug when using a custom protocol + esm workers.

By using a proxy to wrap over the worker it effectively lazy loads so the blocking code is deferred

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
