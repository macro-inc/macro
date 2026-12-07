---
pr: 10572
title: "fix(native): show network failures as network errors"
date: 2026-11-16
area: "native"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-canvas/queries/canvas-session.ts"
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
  - "apps/web/src/lib/core/util/safeFetch.spec.ts"
  - "apps/web/src/lib/core/util/safeFetch.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/fetchBinary.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/fetchPresigned.ts"
severity: user-facing
source: enriched
---

# fix(native): show network failures as network errors

[#10572](https://github.com/macro-inc/macro/pull/10572), merged 2026-11-16.

## Symptom

An Android canvas open failure displayed raw transport text and an internal host. Browser transport failures could also be presented as unknown errors.

## Root cause

`safeFetch` only recognized one exact browser TypeError string, missing other browser messages and string errors from native HTTP.

## Fix

`platformFetch.ts` normalizes native transport failures, and `safeFetch.ts` and `fetchBinary.ts` classify fetch TypeErrors. `canvas-session.ts` shows a user-facing network message without the transport internals.

## How it was found

A failed Android canvas open showed the native transport string in the error view.

## Prevention

`apps/web/src/lib/core/util/platformFetch.test.ts` covers native fetch error normalization.

## Prior art

None found.
