---
pr: 2617
title: "fix(port-maxxing): remove hmr port option to default to same as http port"
date: 2026-04-16
area: "port-maxxing"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: backfilled
---

# fix(port-maxxing): remove hmr port option to default to same as http port

[#2617](https://github.com/macro-inc/macro/pull/2617), merged 2026-04-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

calling "PORT=3002 bun run dev" but calling "bun run dev -- --port 3002" would not let you port-max because it would leave multiple local front crosstalking on port:3000 (from env) and break. Vite's default behavior is to use the http port for the ws hmr connection as well

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
