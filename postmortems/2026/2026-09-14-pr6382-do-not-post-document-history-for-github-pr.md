---
pr: 6382
title: "fix(web): do not post document history for GitHub PR entities"
date: 2026-09-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/internal/trackBlockOpened.test.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
severity: user-facing
source: enriched
---

# fix(web): do not post document history for GitHub PR entities

[#6382](https://github.com/macro-inc/macro/pull/6382), merged 2026-09-14.

## Symptom

Opening a GitHub pull request block triggered a document-history request that returned 401.

## Root cause

The block-to-item mapping in `itemType.ts` classified the pull request as a document, so document access checks ran on a foreign entity ID.

## Fix

The mapper returns `foreign` for a pull request block. `trackBlockOpened.ts` omits that type from document history tracking.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/service-clients/service-storage/itemType.test.ts` checks the pull-request mapping.

## Prior art

None found.
