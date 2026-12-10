---
pr: 779
title: "fix(crm): hide the phone create button while rows are selected"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/mobile-create.test.ts"
  - "apps/web/src/features/crm/core/mobile-create.ts"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr779-hide-the-phone-create-button-while-rows-are-selected.md"
severity: user-facing
source: written
---

# fix(crm): hide the phone create button while rows are selected

[#779](https://github.com/macro-inc/macro-internal/pull/779).

## Symptom

On a phone (390x844), once rows were selected in Companies or People, the floating **+ Company** or **+ Contact** button sat on top of the selection toolbar above the dock and covered its last buttons, which looked dimmed behind it.

## Root cause

The phone create button and the selection toolbar occupy the same spot above the dock, and nothing decided between them. The CRM workspace's claim on the floating slot (`crmWorkspaceMobileCreate`) depended on access, tab and pipeline, never on the selection, so the button stayed while the toolbar was shown. The selection toolbar is portaled into its own layer and takes no part in the floating-slot priorities.

## Fix

`crmWorkspaceMobileCreate` returns `suppress` while the workspace list has a selection, so the workspace claims the floating slot empty (which also keeps the app-wide fallback button away), and the button returns when the selection clears. The workspace context's selection contract now exposes `count`.

## How it was found

Seen during the phone walk of the bulk Archive change (#753) on its PR preview, 2026-12-10.

## Prevention

`mobile-create.test.ts` checks that Companies and People with a selection suppress the button. Phone Mail shows the same overlap with **+ Email**; a fix in the shared selection toolbar (claiming the floating slot itself while it is shown on touch) would cover every list and supersede this one.

## Prior art

- macro #14396 (`2026-12-06-pr14396-contextual-mobile-create-button-across-crm-views.md`): introduced `crmWorkspaceMobileCreate` and the CRM floating-slot priorities; a view hides the button by claiming the slot empty, which this fix reuses.
- macro #8634 (`2026-10-23-pr8634-keep-the-phone-new-button-off-the-full-screen.md`): the phone New button showed over the full-screen email composer; fixed with an empty claim on the same slot while the composer is open.
- macro #13570: kept the selection toolbar above the agent input with a `bottomInset` prop; moving the toolbar is the alternative to hiding the button, but on a phone the button would then sit over the list instead.
- macro #13391 (`2026-12-03-pr13391-return-focus-to-the-list-when-clear-takes-the.md`): Clear on the toolbar returns focus to the list; the button's return after Clear takes no focus.
