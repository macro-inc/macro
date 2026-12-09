---
pr: 9585
title: "fix(settings): show the catalog logo on connected app rows"
date: 2026-11-04
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/ComposerAddMenu.test.tsx"
  - "apps/web/src/features/agents-view/views/ComposerAddMenu.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/PipedreamAppPicker.tsx"
  - "apps/web/src/features/settings/connections/leftover-row.tsx"
  - "apps/web/src/lib/core/pipedream/ConnectedAppIcon.test.tsx"
  - "apps/web/src/lib/core/pipedream/ConnectedAppIcon.tsx"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
severity: user-facing
source: enriched
---

# fix(settings): show the catalog logo on connected app rows

[#9585](https://github.com/macro-inc/macro/pull/9585), merged 2026-11-04.

## Symptom

Connected apps without bundled icons showed a generic plug, even though their catalog entries showed a logo.

## Root cause

Connection records exposed only the slug, and connected rows used the fallback icon without looking up the catalog.

## Fix

`ConnectedAppIcon.tsx` resolves the slug through a shared 50-item catalog query and falls back when no logo is available. Integrations, the app picker, and `ComposerAddMenu.tsx` use the shared component.

## How it was found

_not recorded_

## Prevention

`ConnectedAppIcon.test.tsx`, `ComposerAddMenu.test.tsx`, and `Agents.test.tsx` cover logo resolution and the updated callers.

## Prior art

None found.
