---
pr: 10494
title: "fix(ui): keep header controls at one height per bar"
date: 2026-11-13
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/block-code/component/CodeModeControl.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/block-email/views/email-thread.tsx"
  - "apps/web/src/features/block-form/form-block.tsx"
  - "apps/web/src/features/block-pr/component/PullRequestActionsButton.tsx"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/block-project/component/Block.tsx"
  - "apps/web/src/features/block-project/component/TopBar.tsx"
  - "apps/web/src/features/block-spreadsheet/SpreadsheetBlock.tsx"
  - "apps/web/src/features/block-write/DocxBlock.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calls-view/components/calls-header.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/chat/ChatWithAgentButton.tsx"
  - "apps/web/src/features/crm/components/people-display-menu.tsx"
  - "apps/web/src/features/crm/components/record-tabs.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/drive-view/views/CanvasDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
  - "apps/web/src/features/entity/EntitySelectionToolbarModal.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-clear-menu.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-filter-menu.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsControls.tsx"
  - "apps/web/src/features/routines/components/routine-run-button.tsx"
  - "apps/web/src/features/scheduling/components/booking-page-editor.tsx"
  - "apps/web/src/features/scheduling/components/scheduling-filters.tsx"
  - "apps/web/src/features/scheduling/views/bookings-view.tsx"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(ui): keep header controls at one height per bar

[#10494](https://github.com/macro-inc/macro/pull/10494), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Several desktop headers mixed control heights in one row. The calendar toolbar showed it most clearly: Booking links, New and Search were 32px while the Today/previous/next and Week islands were 28px.

An audit of every list and block header found the same causes elsewhere:

- **List headers** put default (`sm`, 28px) `HeaderActionGroup` islands beside the 32px New and Search controls.
- **Detail and block headers** put an ungrouped labelled action (32px) or 32px section tabs beside 28px islands.
- A few bars had a single odd control: a bordered split button (30px), 32px actions in the 24px sidebar header, 28px buttons in the 32px selection toolbar.

## Fix

List headers use `md` islands with `icon-md` segments, as Tasks, Email and Drive already did:

- Calendar: navigation and view islands
- Reviews, Calls, Projects, CRM companies and people, and the shared Soup list header
- Scheduling: booking filters and booking page changes
- Saved-view actions in Tasks and Email
- Folder block header (islands, Share and the side panel toggle match its New button)

Detail and block headers keep 28px controls:

- The ungrouped action sits in an island with `grouped`: Ask Macro in the document (docx) and spreadsheet block headers and the canvas and PDF file detail headers; Call in the channel block header; copy link and archive in the contact and company block headers; Publish / Open form in the form block header
- Section `Tabs` use `size="sm"`: channel, project detail, CRM record, and the HTML Render/Code switch
- The CRM pipeline actions trigger is `icon-sm`
- The pull request actions split button drops its border, so it is 28px, not 30px

Other bars:

- Notifications list header: filter, clear and settings are 24px (`icon-xs`, `xs` when the filter shows its count), matching the sidebar toggle
- Multi-select toolbar: close and Restore are 32px, matching Actions and Clear
- Routine header: the Run now split button is `md` without its border, 32px beside the 32px tabs
- Split header: a block whose header is 32px passes `size="md"` to `SplitHeaderRight`; the header's own previous/next island then renders at 32px. Mail and the folder block declare it.

Supporting changes: `SidePanel.Layout` takes `headerToggleSize`; `RecordVisibilityFilter`, `SchedulingFilters` and `ChatWithAgentButton` take `size`; the Soup filter, sort and group triggers and the CRM display and views triggers always render `icon-md` (their grouped uses are all list headers). FE-62 in the design-system rule, the web agent guide and the UI conventions state the one-height rule, including `sm` tabs in detail headers.

Measured in Chromium with the real components: the calendar toolbar went from 28 / 28 / 32 / 32 / 32 to 32 across the row, and each pattern above went from mixed to a single height.

Not changed: view skeletons still draw 32px tab placeholders for the detail headers whose tabs are now 28px.

Local checks: Biome passes on the changed files; the web type check reports nothing in them; the affected unit tests pass. `just check` (ast-grep rules) was not run locally.

---
_Generated by [Claude Code](https://claude.ai/code/session_01QNf2TQYJ6wNWjKjXrmesnh)_

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
