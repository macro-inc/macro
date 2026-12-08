---
pr: 10258
title: "fix(runtimes): make Approve in Pending requests respond on the first click"
date: 2026-11-10
area: "runtimes"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/runtime-sharing/browser-test/fixture.tsx"
  - "apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts"
  - "apps/web/src/features/runtime-sharing/browser-test/vite.config.ts"
  - "apps/web/src/features/settings/components/pending-requests-section.test.tsx"
  - "apps/web/src/features/settings/components/pending-requests-section.tsx"
severity: user-facing
source: enriched
---

# fix(runtimes): make Approve in Pending requests respond on the first click

[#10258](https://github.com/macro-inc/macro/pull/10258), merged 2026-11-10.

## Symptom

Approve in Settings → Machines → Pending requests could do nothing until the page was reloaded.

## Root cause

`pendingRuntimeRequests` produced fresh row objects on each refetch, and object-keyed rendering remounted the sharing sources, whose mount reads restarted the loop.

## Fix

`pending-requests-section.tsx` keys rows by request ID and reads current data without remounting the row. A click can finish on the mounted button through a refresh.

## How it was found

Development traces showed repeated reads and no resolution POST until reload, after which the request completed promptly.

## Prevention

`apps/web/src/features/settings/components/pending-requests-section.test.tsx` and `apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts` cover stable rows and approval.

## Prior art

None found.
