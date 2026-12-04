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
source: backfilled
---

# fix(native): show network failures as network errors

[#10572](https://github.com/macro-inc/macro/pull/10572), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

In the native apps, a request that got no response showed the person raw transport text. Opening a canvas on Android failed with "An unknown error occurred: error sending request for url (https://sync-service-prod2.macroverse.workers.dev/document/<id>/exists) Retry", which names an internal host and explains nothing.

The native HTTP plugin rejects with its Rust error text (a string) when no response arrives. Browser fetch rejects with a `TypeError`. `safeFetch` only recognised Chrome's exact `TypeError('Failed to fetch')`, so every native DNS, connect or TLS failure became `UNKNOWN_ERROR` with the raw text as its message. Safari's "Load failed" was misread the same way. The canvas then rendered that message as-is.

Task: https://macro.com/app/task/01a1d18b-5960-7c9f-844c-500f518553b3

## Fix

```
plugin-http rejects "error sending request for url (...)"   (string)
  └─ platformFetch: not aborted, not a scope denial → throw TypeError(same text)
       └─ tracedFetch span records the text (unchanged telemetry)
       └─ safeFetch / fetchBinary / fetchPresigned: any TypeError → NETWORK_ERROR
            └─ canvas open fails with NETWORK_ERROR → friendly message, Retry
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/platformFetch.test.ts`
- `apps/web/src/lib/core/util/safeFetch.spec.ts`

## Prior art

_not recorded_
