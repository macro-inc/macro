---
pr: 12815
title: "fix(agent-screen): say a restored screen's computer was deleted instead of connecting"
date: 2026-12-02
area: "agent-screen"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/browser-test/viewer.tsx"
  - "apps/web/src/features/agent-screen/components/screen-overlay.tsx"
  - "apps/web/src/features/agent-screen/core/harness-listing.test.ts"
  - "apps/web/src/features/agent-screen/core/harness-listing.ts"
  - "apps/web/src/features/agent-screen/core/screen-status.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-session.test.ts"
  - "apps/web/src/features/agent-screen/primitives/screen-session.ts"
  - "apps/web/src/features/agent-screen/route-views.test.tsx"
  - "apps/web/src/features/agent-screen/route-views.tsx"
  - "apps/web/src/features/agent-screen/views/agent-screen.test.tsx"
  - "apps/web/src/features/agent-screen/views/shared/agent-screen-model.ts"
  - "apps/web/src/features/agent-screen/views/shared/labels.ts"
  - "apps/web/src/features/agent-screen/views/shared/screen-picture.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-screen.ts"
  - "apps/web/src/lib/queries/team-agents/team-agents.test.tsx"
  - "apps/web/src/lib/queries/team-agents/team-agents.ts"
  - "docs/agent-guide/agent-screen.md"
severity: user-facing
source: enriched
---

# fix(agent-screen): say a restored screen's computer was deleted instead of connecting

[#12815](https://github.com/macro-inc/macro/pull/12815), merged 2026-12-02.

## Symptom

A restored screen pane for a deleted computer could end with no explanation or Close action. A stale machine list could also keep offering that screen.

## Root cause

The screen ticket's unknown-harness response was treated as a generic ended state, and teammate creation and deletion did not invalidate the harness list.

## Fix

The screen flow maps the ticket's 404 and the disappearance of a previously listed machine to a deleted state. `screen-overlay.tsx` names the cause and offers Close, and teammate mutations refresh the list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agent-screen/primitives/screen-session.test.ts`, `core/harness-listing.test.ts`, and `views/agent-screen.test.tsx` cover deleted screens and the overlay.

## Prior art

None found.
