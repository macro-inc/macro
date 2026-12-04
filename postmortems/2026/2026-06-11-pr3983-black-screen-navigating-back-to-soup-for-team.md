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
source: enriched
---

# fix(soup): black screen navigating back to soup for team-less users

[#3983](https://github.com/macro-inc/macro/pull/3983), merged 2026-06-11.

## Symptom

Navigating back to a unified list could black out the split for about 2.4 seconds for users without a team.

## Root cause

`useIsTeamAdmin` read pending team data below a Suspense boundary with no fallback. The required membership extractor made `GET /team` return 401 for a user without membership, triggering token refresh and retries.

## Fix

`get_team.rs` uses an optional membership extractor and returns a team-not-found error for missing membership. In `queries/team/teams.ts`, `useIsTeamAdmin` uses `queryReadyGate` and returns false until the data is ready.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
