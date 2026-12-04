---
pr: 7018
title: "fix(email): restore topbar actions"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/entity-detail/use-list-navigation-hotkeys.ts"
  - "apps/web/src/features/block-email/EmailThreadHostView.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadControls.tsx"
  - "apps/web/src/features/block-email/component/TopBar.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/lib/split-router/integrations/solid-router.ts"
  - "apps/web/src/lib/split-router/location-sync.ts"
  - "apps/web/src/lib/split-router/tests/solid-router-location.test.ts"
  - "apps/web/src/lib/split-router/tests/solid.test.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): restore topbar actions

[#7018](https://github.com/macro-inc/macro/pull/7018), merged 2026-09-25.

## Symptom

Detail top-bar actions were missing in routed views.

## Root cause

_not recorded_

## Fix

Update `SplitHeader.tsx` to use list-detail navigation targets for its navigation buttons. Wire the list navigation hotkeys and email thread top bar into the routed detail view.

## How it was found

_not recorded_

## Prevention

Update split-router tests in `apps/web/src/lib/split-router/tests/solid-router-location.test.ts` and `solid.test.tsx`.

## Prior art

None found.
