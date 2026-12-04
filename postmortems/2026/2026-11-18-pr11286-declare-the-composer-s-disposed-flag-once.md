---
pr: 11286
title: "fix(email-compose): declare the composer's disposed flag once"
date: 2026-11-18
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): declare the composer's disposed flag once

[#11286](https://github.com/macro-inc/macro/pull/11286), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Two changes merged the same day each declared `let disposed` in the email composer's setup function. Each passed CI on its own; together `email-composer.ts` fails with `TS2451: Cannot redeclare block-scoped variable 'disposed'`, so the web app's type check, build and tests fail on `main` and on every PR that merges it.

## Fix

- Remove the second declaration and its `onCleanup`. The already-sent settlement now reads the flag the sent-thread follower declares earlier in the same function, which is set by the same cleanup.

Proved by `PR CI` on this branch: the web app type check and build are the checks that fail on `main`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
