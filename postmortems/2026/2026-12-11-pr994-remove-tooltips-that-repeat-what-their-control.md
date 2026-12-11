---
pr: 994
title: "fix(tooltips): remove tooltips that repeat what their control already shows"
date: 2026-12-11
area: "tooltips"
crates:
  - "checks"
  - "marketing"
  - "web"
paths:
  - "checks/checks/python/tooltip_similarity.py"
  - "checks/tests/test_tooltip_similarity.py"
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/components/app/HeaderActionButton.tsx"
  - "apps/web/src/features/channel/components/SystemActivityRow.tsx"
  - "apps/web/src/features/channel/components/AccessRequestActivityRow.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
  - ".agents/rules/web/ui.md"
  - ".agents/rules/web/ui-primitives.md"
  - "apps/marketing/src/features/marketing/components/DemoAgentMessage.tsx"
  - "apps/marketing/src/features/marketing/components/calls/CallChannel.tsx"
  - "apps/marketing/src/features/marketing/components/calls/CallRecord.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/TaskProjectView.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/TasksWorkspace.tsx"
  - "apps/marketing/src/features/marketing/components/title-while-text-hidden.ts"
  - "apps/marketing/src/features/marketing/components/workspace/CompanyRecord.tsx"
  - "apps/marketing/src/features/marketing/components/workspace/workspace-companies.css"
  - "apps/marketing/src/features/setup/flow/shared.tsx"
  - "apps/web/src/components/app/HeaderActionButton.test.tsx"
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
  - "apps/web/src/components/gantt/gantt-markers.tsx"
  - "apps/web/src/components/ui/components/Button.test.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/Calendar.tsx"
  - "apps/web/src/components/ui/components/TabSelector.docs.tsx"
  - "apps/web/src/components/ui/components/Tooltip.docs.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/view-shell/ListViewMenu.tsx"
  - "apps/web/src/features/account-manager/account-manager-card.tsx"
  - "apps/web/src/features/agent-reviews/components/import-plan-row.tsx"
  - "apps/web/src/features/agent-screen/dm-screen-button.tsx"
  - "apps/web/src/features/agents-view/components/AgentPickerIdentity.tsx"
  - "apps/web/src/features/block-agent/component/parts/AttachmentPart.tsx"
  - "apps/web/src/features/block-agent/component/sidepanel/AgentSidePanelSections.tsx"
  - "apps/web/src/features/block-agent/components/session-event-row.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "apps/web/src/features/block-call/views/mobile/call-recording-header.tsx"
  - "apps/web/src/features/block-canvas/components/inspector-select.tsx"
  - "apps/web/src/features/block-fig/components/component-section.tsx"
  - "apps/web/src/features/block-fig/components/design-panel.tsx"
  - "apps/web/src/features/block-fig/components/instance-section.tsx"
  - "apps/web/src/features/block-fig/components/property-controls.tsx"
  - "apps/web/src/features/block-fig/components/variable-controls.tsx"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
  - "apps/web/src/features/block-form/views/builder-view.tsx"
  - "apps/web/src/features/block-md/component/RecoverTaskDrafts.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/GithubSidePanelSection.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "apps/web/src/features/block-pptx/components/selection-pane.tsx"
  - "apps/web/src/features/block-pptx/components/slide-rail.tsx"
  - "apps/web/src/features/block-pptx/components/smartart/smartart-dialog.tsx"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-merge-box.tsx"
  - "apps/web/src/features/block-psd/components/fields.tsx"
  - "apps/web/src/features/block-psd/components/layer-row.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetSheetTabs.tsx"
  - "apps/web/src/features/block-spreadsheet/components/TableMenu.tsx"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/changes/components/ChangesHeader.tsx"
  - "apps/web/src/features/changes/components/ChangesNotice.tsx"
  - "apps/web/src/features/channel-notification-stacks/components/stack-list.tsx"
  - "apps/web/src/features/channel/Call/NewMeetingButton.tsx"
  - "apps/web/src/features/channel/Participants/ChannelJoinLinkButton.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelNameDialog.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
  - "apps/web/src/features/channels-view/components/rail/SmartTagDialog.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/SmartTagDialog.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionDialog.tsx"
  - "apps/web/src/features/chat/ChatWithAgentButton.tsx"
  - "apps/web/src/features/command/components/LauncherDetails.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/components/contact-role-property.tsx"
  - "apps/web/src/features/crm/components/pipeline-entry-cards.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/company-list-membership.tsx"
  - "apps/web/src/features/crm/views/export-companies.tsx"
  - "apps/web/src/features/crm/views/record-actions.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/database-query/components/pie-chart.tsx"
  - "apps/web/src/features/database-query/views/query-editor.tsx"
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/database-mention-label.tsx"
  - "apps/web/src/features/database/components/database-table-summary.tsx"
  - "apps/web/src/features/database/components/database-toolbar.tsx"
  - "apps/web/src/features/database/components/record-panel.tsx"
  - "apps/web/src/features/database/components/table-navigation.tsx"
  - "apps/web/src/features/database/components/view-control-popover.tsx"
  - "apps/web/src/features/devtools/tabs/wasm/WasmTab.tsx"
  - "apps/web/src/features/drive-view/components/folder-composer.tsx"
  - "apps/web/src/features/drive-view/components/redesign/redesign-breadcrumbs.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-grid.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-starred.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-trash.tsx"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkRenameEntitiesView.tsx"
paths_total: 145
severity: user-facing
source: written
---

# fix(tooltips): remove tooltips that repeat what their control already shows

[#994](https://github.com/macro-inc/macro-internal/pull/994).

## Symptom

Across the app, hovering a control showed a tooltip or native title with the same words the control already showed: a channel activity line repeated itself, labelled buttons showed their own label, and names that fit showed themselves again. On a task's side panel, an empty property's "No Assignees set" card sat over "Assign to agent" and took its clicks.

## Root cause

Tooltips were added unconditionally to labels and to text that might truncate, and the redundant-tooltip check (`tooltip_similarity.py`) only compared static strings: a tooltip built from the same expression its trigger renders (`label={props.text}` over `{props.text}`) passed, and its `BASELINE` kept 15 known violations. The side panel passed every property value through a hover card whose empty fallback restated the empty state and overlapped the button beside it.

## Fix

Removed tooltips and titles that only repeat their control. Text that can truncate opens its tooltip only while it is cut off (`measureTarget`, now line-clamp aware, and a shared `TruncatedText`); labels a narrow header hides keep a tooltip only while hidden, measured when it opens (`measureTarget` also counts unrendered text) rather than read from layout in a `disabled` getter, which could leave the tooltip unable to open after a re-render. Board, pipeline and gantt cells use `TruncatedCellText`, a native title set on hover only while cut off, so no cell mounts a tooltip root. The empty-value hover card is disabled on the side panel's property rows.

## How it was found

A user report of a channel activity line repeating itself on hover, and a report of the empty Assignees card covering "Assign to agent"; both reproduced on dev.

## Prevention

`tooltip_similarity.py` now compares expressions on both sides, flags a truncating trigger without `measureTarget`, and runs with an empty baseline in every PR's CI gate; `checks/tests/test_tooltip_similarity.py` covers the dynamic and truncation cases, and `HeaderActionButton.test.tsx` fails if a hidden label's tooltip stops opening after a re-render. FE-24 says a tooltip never repeats visible text or covers a neighbor.

## Prior art

- [#13808](https://github.com/macro-inc/macro/pull/13808): removed redundant header tooltips view by view, without enforcement, so the pattern came back elsewhere.
- [#366](https://github.com/macro-inc/macro-internal/pull/366): added `tooltip_similarity.py`; its baseline and static-string matching let dynamic repeats keep shipping.
- [#13282](https://github.com/macro-inc/macro/pull/13282): a tooltip change in a label-collapsing header remounted the button mid-click; the header changes here only gate when an existing tooltip opens.
- [#492](https://github.com/macro-inc/macro-internal/pull/492): another single redundant tooltip removed on customer records.
