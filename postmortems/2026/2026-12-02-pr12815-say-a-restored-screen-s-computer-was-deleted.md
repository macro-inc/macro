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
source: backfilled
---

# fix(agent-screen): say a restored screen's computer was deleted instead of connecting

[#12815](https://github.com/macro-inc/macro/pull/12815), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

After a teammate was deleted and recreated, the app booted into a screen pane restored with the deleted computer's id. It minted a screen ticket for it, got a 404 ("unknown harness"), and left a broken, ended pane with no way to tell why or close it. Separately, creating or deleting a teammate didn't refresh the harness list, so the DM's Screen button could open a deleted computer for up to 15 s.

## Fix

```
open screen/<id>
  ├─ id listed, then dropped while open ─▶ "This computer was deleted" (no ticket)
  └─ otherwise ─▶ mint ticket ─┬─ 200 ─▶ connect as before
                               ├─ 404 ─▶ "This computer was deleted" + Close
                               └─ 403 ─▶ existing access message
```

The harness list only holds computers the viewer can run, so an id missing from it isn't proof of deletion: someone outside the owning team opening a link should still get the access message. The ticket's answer decides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-screen/browser-test/viewer.tsx`
- `apps/web/src/features/agent-screen/core/harness-listing.test.ts`
- `apps/web/src/features/agent-screen/primitives/screen-session.test.ts`
- `apps/web/src/features/agent-screen/route-views.test.tsx`
- `apps/web/src/features/agent-screen/views/agent-screen.test.tsx`
- `apps/web/src/lib/queries/team-agents/team-agents.test.tsx`

## Prior art

_not recorded_
