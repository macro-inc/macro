---
pr: 10544
title: "fix(computers): even out Machines cards and explain failed sizes"
date: 2026-11-12
area: "computers"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/features/settings/codex/components/CodexConnection.tsx"
  - "apps/web/src/features/settings/components/connected-runtimes-section.tsx"
  - "apps/web/src/features/settings/components/local-runtime-card.tsx"
  - "apps/web/src/features/settings/components/pending-requests-section.tsx"
  - "apps/web/src/features/settings/components/teammate-runtimes-section.tsx"
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/features/settings/computers/views/MacroComputers.test.tsx"
  - "apps/web/src/features/settings/computers/views/MacroComputers.tsx"
  - "apps/web/src/features/settings/computers/views/computer-buy-flow.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/queries/computers/computers.ts"
  - "apps/web/src/lib/service-clients/service-auth/computers.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/computers.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(computers): even out Machines cards and explain failed sizes

[#10544](https://github.com/macro-inc/macro/pull/10544), merged 2026-11-12.

## Symptom

Machines settings used uneven card padding, and guided setup could open an empty dialog while machine sizes loaded or failed.

## Root cause

The cards used separate row layouts, and guided setup did not display explicit loading or failure states for sizes.

## Fix

`Harness.tsx` and the machine components share row and section spacing. Guided setup exposes loading and failure states, and the Get a computer row matches other machine rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/computers/views/MacroComputers.test.tsx` and `apps/web/src/lib/service-clients/service-auth/computers.test.ts` cover setup and size lookup behavior.

## Prior art

None found.
