---
pr: 13808
title: "fix(usage): remove the redundant monthly usage tooltip"
date: 2026-12-04
area: "usage"
crates:
  - "web"
paths:
  - "apps/web/src/features/usage/components/monthly-limit.tsx"
  - ".agents/rules/web/ui.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: written
---

# fix(usage): remove the redundant monthly usage tooltip

[#13808](https://github.com/macro-inc/macro/pull/13808), opened 2026-12-04.

## Symptom

Hovering the info icon beside Monthly limit displays an unnecessary
"About monthly usage" tooltip.

## Root cause

The button supplied a tooltip that only named the explanation already available
by clicking the info icon beside its visible section label.

## Fix

Remove the tooltip prop. Preserve the accessible name, click handler, and button
reference used to restore focus when the explanation closes.

## How it was found

A UI report and recording, confirmed against the component and its caller.

## Prevention

The UI guidance now rejects tooltips that only repeat a fully visible label.
No visibility-only regression test was added for this presentation change, in
accordance with the repository's testing guidance. Existing Usage tests pass.

## Prior art

- [#13065](https://github.com/macro-inc/macro/pull/13065): Tooltips do not supply
  accessible button names; preserve the info button's explicit accessible name.
