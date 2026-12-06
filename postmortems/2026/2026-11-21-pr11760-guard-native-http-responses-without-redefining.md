---
pr: 11760
title: "fix(desktop): guard native HTTP responses without redefining their own properties"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/response-observers.test.ts"
  - "apps/web/src/lib/core/util/response-observers.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
severity: user-facing
source: enriched
---

# fix(desktop): guard native HTTP responses without redefining their own properties

[#11760](https://github.com/macro-inc/macro/pull/11760), merged 2026-11-21.

## Symptom

Linux desktop smoke and full tests found native HTTP unreachable before the simulated outage.

## Root cause

The native HTTP response exposed immutable own properties that the CRM response guards tried to redefine.

## Fix

Transfer the same stream to a response with redefinable properties in `apps/web/src/lib/core/util/response-observers.ts` before applying guards. Update the fixture to serve the CRM access check.

## How it was found

A webview health probe showed a TypeError, matching the native smoke and full failures.

## Prevention

Add guarded native response coverage in `response-observers.test.ts` and fixture support in `apps/web/tests/native/fixtures/server.test.ts`.

## Prior art

None found.
