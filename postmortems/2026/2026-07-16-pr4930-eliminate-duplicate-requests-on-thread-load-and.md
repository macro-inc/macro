---
pr: 4930
title: "fix(email): eliminate duplicate requests on thread load and mark-done"
date: 2026-07-16
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/properties/keys.ts"
severity: user-facing
source: enriched
---

# fix(email): eliminate duplicate requests on thread load and mark-done

[#4930](https://github.com/macro-inc/macro/pull/4930), merged 2026-07-16.

## Symptom

Opening an email thread made duplicate property and thread requests. Marking it done could send two archive requests, including opposing values for a thread that was already archived.

## Root cause

`useEntityPropertiesQuery` keyed duplicate requests on the metadata flag, preview fetchers loaded the thread independently, and `EmailContext.archiveThread` invoked both the archive mutation and the mark-done action.

## Fix

`properties/entity.ts` shares a metadata-inclusive query and filters at selection time. `preview/fetchers.ts` reuses the open-thread query. `EmailContext.tsx` routes archive and unarchive through single request paths, and `email/thread.ts` tracks cache changes for external archive requests.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
