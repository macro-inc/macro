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
source: backfilled
---

# fix(desktop): keep Email's header Search on screen in a narrow split pane

[#12007](https://github.com/macro-inc/macro/pull/12007), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-34: Email list header's Search button is cut off in a narrow split pane

## Fix

Email's header only collapsed its view options, so in a pane about 260-300px wide the full-width Focus/Signal/Noise tabs left the actions row a few pixels and Search scrolled out of it. The header now drops the inbox tabs' labels next (icons alone, the labels kept as names and tooltips, the way Reviews' header does), and the icon map moves to `tab-icons.ts` so the sidebar and header share it.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-34/evidence/after-run.log` and `after-run-full.log`: smoke and full native E2E pass, including "Email header fits a third of a 900px window and restores its labels". The native fixture now answers the `RunningTimer` query, which had been failing smoke before it reached any Email check.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run src/features/email-view` (352 pass), `bun run native:e2e:smoke`, `bun run native:e2e`. `native:e2e:check` (a TS2367 in `developmentProxy.ts`) and one `native:e2e:fixtures` matrix test (`autoJoinTeam`) fail the same way on the base commit.

## Prior art

_not recorded_
