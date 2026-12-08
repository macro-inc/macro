---
pr: 13050
title: "fix(email): keep the open thread and selection when another row is done"
date: 2026-12-02
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.test.ts"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(email): keep the open thread and selection when another row is done

[#13050](https://github.com/macro-inc/macro/pull/13050), merged 2026-12-02.

## Symptom

Marking a different email thread done or setting a reminder could clear selection and
advance the cursor away from the thread open in the reading pane.

## Root cause

Mail moved the cursor to the acted-on row but did not tell shared entity actions which
thread was open.

## Fix

`apps/web/src/features/email-view/primitives/create-email-open-thread.ts` tracks the
pane's open thread and pending keyboard follow. `components/EmailList.tsx` uses it to
preserve the open thread and restore list focus when an action targets another row.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/primitives/create-email-open-thread.test.ts` covers
the open thread and pending follow behavior.

## Prior art

None found.
