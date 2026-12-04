---
pr: 8478
title: "fix(email): keep cached mail usable after offline launches"
date: 2026-10-21
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx"
  - "apps/web/src/features/email-thread/email-thread-operations.test.tsx"
  - "apps/web/src/features/email-thread/email-thread-operations.tsx"
  - "apps/web/src/lib/core/context/emailLinks.test.tsx"
  - "apps/web/src/lib/core/context/emailLinks.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep cached mail usable after offline launches

[#8478](https://github.com/macro-inc/macro/pull/8478), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

After a cold offline launch, Mail could show an empty list or leave a
cached email body on Loading even after GraphQL backfill completed.
Optional REST metadata reads suspended the surrounding cached content.
On mobile, the first Mail visit could also lose its filter controls when
the view mounted before the split header's portal targets.

## Fix

- Gate optional inbox attribution and email operation status on query
  readiness so cached rows and bodies remain visible while metadata is
  fetching, paused, or disabled.
- Make split header portal targets reactive and clear them only while
  owned by the retiring header, preserving controls across delayed mounts
  and header replacement.
- Cover the failures with real TanStack Query/Suspense regressions and a
  split panel/header mounting regression; document native cold-offline
  Mail verification and portal target ownership.

Before the main integration merge, the packaged Tauri iOS app was
cold-launched with development service traffic blocked. Signal/Noise lists, cached email bodies, and mobile
filter controls rendered; reads also worked under a 256 Kbit/s profile
with added latency and packet loss. Automatic read-status updates drained
after connectivity returned. The merged branch preserves the same guards
and header fix alongside main's read-notice handling. Simulator images
remain local because they contain mailbox content and this repository is
public.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx`
- `apps/web/src/features/email-thread/email-thread-operations.test.tsx`
- `apps/web/src/lib/core/context/emailLinks.test.tsx`

## Prior art

_not recorded_
