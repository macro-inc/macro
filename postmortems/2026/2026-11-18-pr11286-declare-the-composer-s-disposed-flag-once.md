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
source: enriched
---

# fix(email-compose): declare the composer's disposed flag once

[#11286](https://github.com/macro-inc/macro/pull/11286), merged 2026-11-18.

## Symptom

The web app type check, build, and tests failed with `TS2451` for `disposed`.

## Root cause

Two merged changes declared `let disposed` in the same `createEmailComposer` scope.

## Fix

`email-composer.ts` removes the second declaration and its cleanup. The already-sent settlement uses the shared flag set by the existing cleanup.

## How it was found

CI reported the duplicate block-scoped declaration.

## Prevention

No new regression test added.

## Prior art

None found.
