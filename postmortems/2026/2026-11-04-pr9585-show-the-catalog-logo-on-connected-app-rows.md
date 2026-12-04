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
source: backfilled
---

# fix(settings): show the catalog logo on connected app rows

[#9585](https://github.com/macro-inc/macro/pull/9585), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Connected apps with no bundled icon show the generic plug in Integrations, the agent composer, and the app picker, while the same app shows its real logo once disconnected. Connection records carry only a slug, so these rows had no logo to show. You can see it on dev as `connect@`: Airtable, Calendly, ClickUp and the rest are all plugs.

`ConnectedAppIcon` looks the slug up in the catalog and falls back to today's icon when it finds nothing. It reads one 50-entry catalog page, because the default page of 20 is smaller than Macro Connect's 24 slugs. That covers all of Connect's catalog and Pipedream's most popular apps.

This also changes rows for people without the Connect flag: Pipedream apps in that first page now show their logos instead of a plug.

Checked: `vitest` on `lib/core/pipedream`, `features/settings`, and `ComposerAddMenu` (378 pass); `tsc` clean. I have not seen this change running in a browser, since it needs a dev deploy.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/ComposerAddMenu.test.tsx`
- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/lib/core/pipedream/ConnectedAppIcon.test.tsx`

## Prior art

_not recorded_
