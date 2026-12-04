---
pr: 3983
title: "fix(soup): black screen navigating back to soup for team-less users"
date: 2026-06-11
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/team/teams.ts"
  - "rust/cloud-storage/teams/src/inbound/axum_router/get_team.rs"
severity: user-facing
source: backfilled
---

# fix(soup): black screen navigating back to soup for team-less users

[#3983](https://github.com/macro-inc/macro/pull/3983), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Navigating back to a soup view black-screened the whole split pane for ~2.4s for users without a team: `useIsTeamAdmin` read the pending team query under the fallback-less SplitPanel Suspense, while `GET /team` 401'd ("not in a team") and the client burned through jwt refresh+retry cycles that can never succeed. `GET /team` now resolves membership via the optional extractor and returns 404 when the user has no team, and `useIsTeamAdmin` gates the read with `queryReadyGate` so it resolves to `false` instead of suspending.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
