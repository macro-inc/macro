---
pr: 12140
title: "fix(desktop): serve the Mail labels read in the native E2E fixture"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/runner.ts"
severity: internal
source: enriched
---

# fix(desktop): serve the Mail labels read in the native E2E fixture

[#12140](https://github.com/macro-inc/macro/pull/12140), merged 2026-11-25.

## Symptom

Linux native end-to-end runs failed at the Mail step on an unhandled label read.

## Root cause

The strict fixture in `tests/native/fixtures/bootstrap.ts` lacked a response for `GET /email/email/labels`.

## Fix

The fixture returns a typed empty label list. The native runner also returns to the Email surface after the Calendar step.

## How it was found

The native smoke run identified unhandled fixture requests.

## Prevention

`tests/native/fixtures/server.test.ts` checks the empty labels response.

## Prior art

None found.
