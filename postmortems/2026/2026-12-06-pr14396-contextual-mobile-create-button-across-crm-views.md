---
pr: 14396
title: "fix(crm): match phone floating create button to active CRM view"
date: 2026-12-06
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/activity-tasks-adapter.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/browser-test/mobile-create.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/mobile-create.html"
  - "apps/web/src/features/crm/browser-test/mobile-create.tsx"
  - "apps/web/src/features/crm/components/crm-mobile-create-pill.tsx"
  - "apps/web/src/features/crm/core/mobile-create.test.ts"
  - "apps/web/src/features/crm/core/mobile-create.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/pipeline-add-entry.tsx"
  - "apps/web/src/features/crm/views/activity-section.tsx"
  - "apps/web/src/features/crm/views/activity.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/mobile/pipeline-add-entry.tsx"
  - "apps/web/src/features/crm/views/pipeline-add-entry.tsx"
  - "apps/web/src/lib/i18n/locales/en/mobile.ts"
  - "docs/agent-guide/crm.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: written
---

# fix(crm): match phone floating create button to active CRM view

[#14396](https://github.com/macro-inc/macro/pull/14396), merged 2026-12-06.

## Symptom

On phones, the bottom-right floating create pill in Customers always read **+ Company** across every sub-view: People (beside a duplicate inline **New contact** button in the header), contact pipelines, generic pipelines, Sales Tasks / Email / Notes / Calls (each beside a duplicate inline header create button), and CRM Settings.

## Root cause

`MobilePageActionRow` mounts `MobilePageCreateButton` inside `FloatRegion` (`region="accessory"`, `priority={-1}`), and `MobilePageCreateButton` only checks the top-level `foregroundView()` (`'companies'`), unconditionally mapping every `/app/companies*` route to `+ Company` (`openCreateCompanyModal`) whenever `crmAccessAllowed()` is true. Unlike CRM record detail sections (`record-section.tsx`) and project Tasks (`new-project-task.tsx`), `CrmWorkspaceView`, `PipelineToolbar`, `ActivitySection`, and `CrmActivityTasks` did not claim the `accessory` `FloatRegion` on touch, leaving the `-1` default exposed while also rendering inline header create buttons.

## Fix

- Add pure decision helpers `crmWorkspaceMobileCreate` and `genericPipelineAddEntryMode` (`apps/web/src/features/crm/core/mobile-create.ts`) and shared touch pill components (`apps/web/src/features/crm/components/crm-mobile-create-pill.tsx`) using `FloatRegion` tiers (`-0.8` narrow detail fallback, `-0.75` workspace list/pipeline, `-0.65` child workspace views, `-0.6` CRM Settings) above `MobilePageActionRow` (`-1`) and below `RecordSection` (`-0.5`).
- On touch with CRM access, show **+ Contact** (`openCreateContactModal`) on People and contact pipelines, **+ Company** (`openCreateCompanyModal`) on Companies, lists, and company pipelines, **+ Entry** (`createRecord`) on editable generic pipelines via the FE-70 split entry `PipelineAddEntry` (`views/pipeline-add-entry.tsx` / `views/mobile/pipeline-add-entry.tsx`), and **+ Task** (with synchronous `triggerFocusNewElement` for iOS keyboard activation), **+ Email**, **+ Note**, or **+ Call** on Sales activity tabs; drop the duplicate inline touch header/toolbar creation buttons on People, editable generic pipelines, and Sales activity tabs while leaving desktop unchanged.
- Claim the slot empty while CRM access is pending or errored, on read-only generic pipelines, loading/unavailable pipelines, narrow detail views without their own accessory, and CRM Settings so `+ Company` cannot bleed through, while letting wide touch tablet keep the list pane's pill beside an Overview detail and letting denied members on shared pipelines keep the app-wide `+ New` menu and editable generic pipeline toolbar action.

## How it was found

Observed while testing CRM People and pipeline lists at phone width (`390x844` with touch emulation) on dev.

## Prevention

Added pure zero-mock unit tests in `apps/web/src/features/crm/core/mobile-create.test.ts`, a real-`CrmWorkspaceView` phone browser test in `apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts`, and a backend-free Playwright browser suite in `apps/web/src/features/crm/browser-test/mobile-create.browser.e2e.ts` exercising `CollectionPanes`, `FloatRegionHost`, `CrmMobileTabs`, `CrmWorkspaceMobileCreatePill`, `ActivitySection`, `PipelineAddEntry`, and `RecordSection` across phone (`390x844` touch), wide touch tablet (`1024x768` touch), and desktop (`1280x800`).

## Prior art

- `postmortems/2026/2026-11-17-pr11088-create-tasks-in-the-project-from-its-floating.md` (#11088) — moved touch creation out of the mobile header into a `FloatRegion` (`priority={-0.5}`) that stays mounted empty when read-only.
- `postmortems/2026/2026-11-18-pr11228-clean-up-all-projects-rows-and-project-tabs-on.md` (#11228) — sibling tabs under one mobile nav route must each own or suppress the floating create slot.
- `postmortems/2026/2026-10-29-pr9135-fit-record-navigation-into-mobile-headers.md` (#9135) — established CRM `RecordSection`'s `FloatRegion` + `MobileCreateButton` pattern while keeping toolbar buttons desktop-only.
- `postmortems/2026/2026-10-29-pr9154-keep-unavailable-email-creation-disabled.md` (#9154) — unmounting a CRM `FloatRegion` override exposes `MobilePageCreateButton`'s default `+ Company`.
- `postmortems/2026/2026-10-23-pr8634-keep-the-phone-new-button-off-the-full-screen.md` (#8634) — empty `FloatRegion` suppresses the `-1` default pill without reserving height.
- `postmortems/2026/2026-11-16-pr10878-raise-the-phone-keyboard-when-rename-opens-its.md` (#10878) — calling `triggerFocusNewElement` synchronously in the tap handler raises the iOS keyboard for lazily mounted composers.
