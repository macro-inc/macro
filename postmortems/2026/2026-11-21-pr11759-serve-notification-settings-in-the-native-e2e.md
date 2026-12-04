---
pr: 11759
title: "fix(desktop): serve notification settings in the native E2E fixture server"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
severity: internal
source: enriched
---

# fix(desktop): serve notification settings in the native E2E fixture server

[#11759](https://github.com/macro-inc/macro/pull/11759), merged 2026-11-21.

## Symptom

Native Linux E2E smoke and full runs failed their unhandled-request assertion at app startup.

## Root cause

The fixture server omitted the channel and section notification settings GET endpoints.

## Fix

Add both startup responses with typed empty override lists in `apps/web/tests/native/fixtures/bootstrap.ts`. This lets the native test app load the same settings endpoints as production.

## How it was found

The native E2E harness reported both unhandled startup requests.

## Prevention

`apps/web/tests/native/fixtures/server.test.ts` checks the responses and absence of fixture request errors.

## Prior art

None found.
