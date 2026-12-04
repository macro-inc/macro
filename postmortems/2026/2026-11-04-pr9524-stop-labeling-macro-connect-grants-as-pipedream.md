---
pr: 9524
title: "fix(connections): stop labeling Macro Connect grants as Pipedream"
date: 2026-11-04
area: "connections"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/PipedreamAiProvider.test.tsx"
  - "apps/web/src/features/settings/connections/PipedreamAiProvider.tsx"
  - "apps/web/src/features/settings/connections/capability-row.test.ts"
  - "apps/web/src/features/settings/connections/capability-row.ts"
  - "apps/web/src/features/settings/connections/model.test.ts"
  - "apps/web/src/features/settings/connections/model.ts"
severity: user-facing
source: backfilled
---

# fix(connections): stop labeling Macro Connect grants as Pipedream

[#9524](https://github.com/macro-inc/macro/pull/9524), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Slack, Linear, Notion, and GitHub provider pages said "Powered by Pipedream" for every `pipedream`-mechanism row, Connect grants included. The API already sent the row's `provider`; the model dropped it.

```diff
 capabilityFacts(row, macroConnectEnabled)
-  mechanism is pipedream -> "Powered by Pipedream"
+  no row, or mechanism is pipedream
+    flag on and (no row, or grant is connect) -> "Powered by Macro Connect"
+    otherwise                                 -> "Powered by Pipedream"
   native MCP -> "<account> · <scope>"
```

The gate is `useFeatureFlag(macroConnect)`, the existing `macro-connect` PostHog flag. No flag change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/connections/PipedreamAiProvider.test.tsx`
- `apps/web/src/features/settings/connections/capability-row.test.ts`
- `apps/web/src/features/settings/connections/model.test.ts`

## Prior art

_not recorded_
