---
pr: 13450
title: "fix(teammate): title call hand-offs and keep raw ids out of tasks"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/place.ts"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/calls/test/session.test.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/capabilities/later/task-text.ts"
  - "packages/teammate/behavior/capabilities/later/test/task-text.test.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): title call hand-offs and keep raw ids out of tasks

[#13450](https://github.com/macro-inc/macro/pull/13450), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Tasks a teammate handed itself from a call were titled with the first six words of the hand-off text, for example "Ann Lee (macro|…) asked me on". The call's brain sees people as "Name [macro|email]", so it copied raw ids into task titles and bodies. Everyone who can see the task then sees them.

## Fix

- **Call hand-off title:** the `hand_off` tool now takes a required `title`, a short imperative about the work that names people by first name (e.g. "Ask Bo about leaving calls when alone"). It is used as written; `workLabel`'s six-word truncation is gone. An empty title is refused.
- **No raw ids in call context:** the brain sees a speaker as their name plus a user mention, never as a bare `[macro|email]`.
- **One path into Macro tasks:** every job's task now goes through `later/task-text.ts`, for call hand-offs and `doLater` alike.
  - In the title, a raw id after a name is dropped and a lone id is removed.
  - In the body, a raw id after a name is dropped and the person is listed once as a mention at the end, so the run still has their id. A lone id becomes a mention.
- **Other paths:** `doLater` takes the label the model writes, with no truncation. Its documentation now asks for the same short imperative title.
- **Tests:** they use the reported example, with neutral names, in both `task-text` and `handOff`, plus the updated session format.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/calls/test/brain.test.ts`
- `packages/teammate/behavior/capabilities/calls/test/session.test.ts`
- `packages/teammate/behavior/capabilities/later/test/task-text.test.ts`

## Prior art

_not recorded_
