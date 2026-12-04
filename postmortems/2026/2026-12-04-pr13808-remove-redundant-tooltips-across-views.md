---
pr: 13808
title: "fix(ui): remove redundant tooltips across views"
date: 2026-12-04
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/usage/components/monthly-limit.tsx"
  - "apps/web/src/components/view-shell/"
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/crm/views/"
  - ".agents/rules/web/ui.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: written
---

# fix(ui): remove redundant tooltips across views

[#13808](https://github.com/macro-inc/macro/pull/13808), opened 2026-12-04.

## Symptom

Hovering the info icon beside Monthly limit displays an unnecessary
"About monthly usage" tooltip. Readable breadcrumbs and labeled New buttons
repeat visible context, ordinary Usage close buttons cover dialog content,
and Customers settings and saved-view controls nest duplicate tooltips.

## Root cause

The button supplied a tooltip that only named the explanation already available
by clicking the info icon beside its visible section label. Shared header
controls supplied unconditional name hints, while some buttons composed their
own tooltip inside an assembled tooltip wrapper.

## Fix

Remove the tooltip prop. Preserve the accessible name, click handler, and button
reference used to restore focus when the explanation closes. Gate breadcrumb
hints on text overflow and New hints on the visible label, preserving compact
controls and explicit contextual hints or shortcuts. Remove the three routine
Usage dialog close hints and the outer Customers tooltip wrappers.

## How it was found

A UI report and recording, confirmed against the component and its caller.

## Prevention

The UI guidance now rejects tooltips that only repeat a fully visible label.
No visibility-only regression test was added for this presentation change, in
accordance with the repository's testing guidance. Existing Usage tests pass.

## Prior art

- [#13065](https://github.com/macro-inc/macro/pull/13065): Tooltips do not supply
  accessible button names; preserve the info button's explicit accessible name.

- [#7285](https://github.com/macro-inc/macro/pull/7285): Keep breadcrumb sizing
  on the tooltip flex item so return labels do not overlap separators.
- [#12464](https://github.com/macro-inc/macro/pull/12464): Keep New tooltip
  conditions in a plain accessor to avoid unowned event-time computations.
- [#13282](https://github.com/macro-inc/macro/pull/13282): Keep controls mounted
  as hints change so pointer gestures and focus survive.
