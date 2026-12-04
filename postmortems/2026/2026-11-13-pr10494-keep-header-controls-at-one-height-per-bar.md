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
source: enriched
---

# fix(ui): keep header controls at one height per bar

[#10494](https://github.com/macro-inc/macro/pull/10494), merged 2026-11-13.

## Symptom

Desktop headers mixed heights within a single row, including 32-pixel actions alongside 28-pixel groups in Calendar.

## Root cause

List headers used default small `HeaderActionGroup` sizing next to medium actions. Some detail bars paired groups with taller standalone controls.

## Fix

List headers use medium groups to match their New and Search controls. Detail and block headers group or resize standalone controls to the smaller height used within each bar.

## How it was found

A list and block header audit identified mixed sizes.

## Prevention

No new regression test added.

## Prior art

None found.
