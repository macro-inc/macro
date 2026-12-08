---
pr: 12007
title: "fix(desktop): keep Email's header Search on screen in a narrow split pane"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/tab-icons.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep Email's header Search on screen in a narrow split pane

[#12007](https://github.com/macro-inc/macro/pull/12007), merged 2026-11-24.

## Symptom

Email's Search control was clipped in a narrow split header.

## Root cause

The header collapsed view options but left full-width Focus, Signal, and Noise labels competing for space.

## Fix

Collapse the inbox tab labels to icons after view options in `EmailHeader.tsx`. Share the icon mapping with the sidebar and retain accessible labels.

## How it was found

A report was reproduced by measuring the Search control beyond the edge of a narrow native split.

## Prevention

Extend `apps/web/tests/native/runner.ts` to check Search at two narrow widths.

## Prior art

- [#11878](https://github.com/macro-inc/macro/pull/11878): Earlier fix to keep Email header Search visible in a narrow window.
