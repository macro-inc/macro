---
pr: 409
title: "fix(settings): lay out Team settings cleanly in narrow panes"
date: 2026-12-04
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/features/settings/TeamGeneral.tsx"
  - "apps/web/tests/functional/settings-narrow-layout.spec.ts"
  - "apps/web/tests/functional/settings-narrow-layout/fixture.tsx"
  - "apps/web/tests/functional/settings-narrow-layout/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-04-pr409-lay-out-team-settings-cleanly-in-narrow-panes.md"
severity: user-facing
source: written
---

# fix(settings): lay out Team settings cleanly in narrow panes

[#409](https://github.com/macro-inc/macro-internal/pull/409), written 2026-12-04.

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

A functional spec (`apps/web/tests/functional/settings-narrow-layout`) lays
out Team › General at 400/560/719/720/1000px panes and on a phone, and fails
when a control overlaps its label, anything draws past its row or scrolls
the page sideways, a title breaks over lines, or link sharing doesn't switch
at 720px. It also checks that a stacked control (Volume) spans its row in a
narrow pane and on a phone.

## Prior art

- [#5217](https://github.com/macro-inc/macro/pull/5217): same row; made the card a container and had Appearance's rows opt into `stackOnNarrow`. Other rows never opted in, which left this one broken; this fix changes the default instead.
- [#9201](https://github.com/macro-inc/macro/pull/9201): tabs in a narrow split clipped; fixed by reacting to the pane's width, not the viewport's, as here.
- [#10869](https://github.com/macro-inc/macro/pull/10869): controls overlapped labels by assuming viewport width; fixed with container queries that stack the control.
- [#13067](https://github.com/macro-inc/macro/pull/13067): segmented Tabs options keep a fixed size as the switch narrows; here the control is swapped for a dropdown rather than compacted.
