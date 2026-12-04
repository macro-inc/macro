---
pr: 14025
title: "fix(settings): lay out Team settings cleanly in narrow panes"
date: 2026-12-04
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/features/settings/TeamGeneral.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/fixture.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/notification-sounds/browser-test/notification-sounds.browser.e2e.ts"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-04-pr14025-lay-out-team-settings-cleanly-in-narrow-panes.md"
severity: user-facing
source: written
---

# fix(settings): lay out Team settings cleanly in narrow panes

[#14025](https://github.com/macro-inc/macro/pull/14025), merged 2026-12-04.

## Symptom

In a narrow split pane, Team › General squeezed the "Default link sharing"
label and description into a one-word column, and its three options drew
over the text.

## Root cause

`SettingsRow` laid its label and control out on one line with the control
`shrink-0`, and only rows that opted into `stackOnNarrow` ever stacked. The
label column had no minimum, so a wide control took the whole row. The
link-sharing control is one ~550px segmented control, wider than a narrow
pane even on a line of its own.

## Fix

`SettingsRow` wraps by default: the label keeps a 10rem minimum beside its
control and the control moves under the label when both don't fit, so every
settings page gets it without opting in. A `stackOnNarrow` row's stacked
control spans the row, as before. Default link sharing shows its segmented
control where the settings page is at least 720px wide and the same choice
as a dropdown below that, by container query.

## How it was found

A user report with a screenshot of the split pane.

## Prevention

The team-agents browser suite lays out Team › General and Members at
400/560/760/1000px panes and on a phone, and fails when a control overlaps
its label, anything draws past its row, or a title breaks over lines. The
notification-sounds suite checks that a stacked control (Volume) spans its
row on a phone.

## Prior art

- [#5217](https://github.com/macro-inc/macro/pull/5217): same row; made the card a container and had Appearance's rows opt into `stackOnNarrow`. Other rows never opted in, which left this one broken; this fix changes the default instead.
- [#9201](https://github.com/macro-inc/macro/pull/9201): tabs in a narrow split clipped; fixed by reacting to the pane's width, not the viewport's, as here.
- [#10869](https://github.com/macro-inc/macro/pull/10869): controls overlapped labels by assuming viewport width; fixed with container queries that stack the control.
- [#13067](https://github.com/macro-inc/macro/pull/13067): segmented Tabs options keep a fixed size as the switch narrows; here the control is swapped for a dropdown rather than compacted.
