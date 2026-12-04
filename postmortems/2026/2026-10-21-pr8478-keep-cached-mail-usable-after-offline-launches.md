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
source: enriched
---

# fix(email): keep cached mail usable after offline launches

[#8478](https://github.com/macro-inc/macro/pull/8478), merged 2026-10-21.

## Symptom

Mail could display an empty list or a loading message after a cold offline start despite cached data. On mobile, filter controls could be missing on the first visit.

## Root cause

Optional inbox and operation metadata read query data before it was ready and suspended cached content. Split header portal refs were plain values and could be set after the view mounted.

## Fix

Guard optional metadata reads with query readiness. Make `SplitPanel` header targets reactive and clear them only if the retiring header still owns them.

## How it was found

_not recorded_

## Prevention

`SplitPanel-header-targets.test.tsx`, `email-thread-operations.test.tsx`, and `emailLinks.test.tsx` cover late targets and metadata readiness.

## Prior art

None found.
