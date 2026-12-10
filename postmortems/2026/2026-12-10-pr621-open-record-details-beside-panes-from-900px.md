---
pr: 621
title: "fix(crm): open record details beside panes from 900px wide"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/tests/functional/crm-record-details-layout.spec.ts"
  - "apps/web/src/features/crm/README.md"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/ui-conventions.md"
  - "postmortems/2026/2026-12-10-pr621-open-record-details-beside-panes-from-900px.md"
severity: user-facing
source: written
---

# fix(crm): open record details beside panes from 900px wide

[#621](https://github.com/macro-inc/macro-internal/pull/621), opened 2026-12-10.

## Symptom

On a 1280px window with the default sidebar, a company's or person's details
card opened over the record instead of beside it, covering the person's
action row (Task, Add to pipeline) until it was closed.

## Root cause

The card opens beside the record only in a pane at least `BESIDE_MIN_PX` wide.
That was 960px, and a 1280px window beside the default sidebar leaves a 959px
pane, so the most common laptop width fell one pixel short and got the
overlay.

## Fix

`BESIDE_MIN_PX` is 900px. At 900px the record keeps its 344px clearance and a
556px column: on dev data the header actions and Pipelines cards stay clear of
the card, the person's header pills wrap at item boundaries, and the longest
Pipelines field label truncates with an ellipsis. Only CRM's `RecordLayout`
opts into opening beside, so no other side panel changes.

## How it was found

A dev walk of the record page at 1280px: the card covered Task and Add to
pipeline. Measured: pane 959px, card 941-1261px, actions 877-1097px.

## Prevention

`crm-record-details-layout.spec.ts` opens a company and a person at 900px and
959px and checks that the card is beside the record and the record ends left
of it, and that the card closes under 900px and reopens at 900px. The tests
fail at 960px. The CRM README and the agent guides state the width.

## Prior art

- [#13398](https://github.com/macro-inc/macro/pull/13398)
  `postmortems/2026/2026-12-03-pr13398-close-record-details-when-another-split-narrows.md`:
  closing the card when another split narrows the pane under the threshold,
  which keeps working at the new width.
- [#9468](https://github.com/macro-inc/macro/pull/9468): added the record's
  action row and the 960px threshold.
