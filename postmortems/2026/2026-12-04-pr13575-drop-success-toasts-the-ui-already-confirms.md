---
pr: 13575
title: "fix(toasts): drop success toasts the UI already confirms"
date: 2026-12-04
area: "toasts"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/agent-navigation/views/agent-navigation.tsx"
  - "apps/web/src/features/block-agent/queries/change-session-archive-state.ts"
  - "apps/web/src/features/block-database/views/mobile/database-header.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-fig/browser-test/collab-fixture.tsx"
  - "apps/web/src/features/block-fig/browser-test/fixture.tsx"
  - "apps/web/src/features/block-fig/context/fig-viewer-context.tsx"
  - "apps/web/src/features/block-fig/fig-block.tsx"
  - "apps/web/src/features/block-fig/primitives/create-fig-review.ts"
  - "apps/web/src/features/block-fig/primitives/create-handoff.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-form/context/form-context.tsx"
  - "apps/web/src/features/block-form/form-composer-actions.tsx"
  - "apps/web/src/features/block-form/form-context-production.tsx"
  - "apps/web/src/features/block-form/queries/form-entity.ts"
  - "apps/web/src/features/block-form/tests/mock-context.ts"
  - "apps/web/src/features/block-form/views/share-tab-view.tsx"
  - "apps/web/src/features/block-md/component/TaskDuplicateMatches.tsx"
  - "apps/web/src/features/block-pdf/util/pdf-file-actions.ts"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/context/pptx-editor-context.tsx"
  - "apps/web/src/features/block-pptx/pptx-block.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.test.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pr/primitives/create-pr-actions.ts"
  - "apps/web/src/features/block-psd/browser-test/collab-fixture.tsx"
  - "apps/web/src/features/block-psd/browser-test/fixture.tsx"
  - "apps/web/src/features/block-psd/context/psd-editor-context.tsx"
  - "apps/web/src/features/block-psd/primitives/create-psd-commands.ts"
  - "apps/web/src/features/block-psd/psd-block.tsx"
  - "apps/web/src/features/block-psd/views/psd-editor.tsx"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "apps/web/src/features/channel/Bots/BotDetailPage.tsx"
  - "apps/web/src/features/channel/Bots/BotInviteSelect.tsx"
  - "apps/web/src/features/channel/Participants/ChannelBotsPanel.tsx"
  - "apps/web/src/features/channel/channel-picture.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelLabelActions.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelSectionNotifications.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/crm-hide-action.ts"
  - "apps/web/src/features/crm/primitives/stage-editor.ts"
  - "apps/web/src/features/crm/queries/settings-commands.ts"
  - "apps/web/src/features/crm/thread-exclusion-adapter.ts"
  - "apps/web/src/features/crm/views/company-visibility-button.tsx"
  - "apps/web/src/features/crm/views/contact-visibility-button.tsx"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/drive-view/drive-folder-actions.tsx"
  - "apps/web/src/features/drive-view/drive-redesign-host.ts"
  - "apps/web/src/features/email-compose/browser-test/android-back-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/schedule-recovery-fixture.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-undo-restoration.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/tests/capabilities.ts"
  - "apps/web/src/features/email-compose/tests/notices.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "apps/web/src/features/meetings/manage-meetings-dialog.tsx"
  - "apps/web/src/features/mobile-onboarding/OnboardingConnectAccounts.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-action.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.ts"
  - "apps/web/src/features/next-soup/actions/make-favorite-action.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-favorite-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-notifications-read-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-unread-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mute-action.ts"
  - "apps/web/src/features/next-soup/actions/make-remove-from-project-action.ts"
  - "apps/web/src/features/next-soup/actions/make-rename-action.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-notices.ts"
  - "apps/web/src/features/paywall/use-checkout-completion-listener.ts"
  - "apps/web/src/features/projects/views/project-entity-action.test.tsx"
  - "apps/web/src/features/projects/views/project-entity-action.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsBoard.tsx"
  - "apps/web/src/features/reviews-view/core/reviews-board.test.ts"
  - "apps/web/src/features/routines/queries/routine-row-operations.test.tsx"
  - "apps/web/src/features/routines/queries/routine-sources.ts"
  - "apps/web/src/features/routines/routine-detail.tsx"
severity: user-facing
source: written
---

# fix(toasts): drop success toasts the UI already confirms

[#13575](https://github.com/macro-inc/macro/pull/13575), merged _not yet_.

## Symptom

Almost every action showed a success toast, including ones whose result was
already on screen (a star, a mute icon, a renamed title, a row that appears or
leaves) or that only confirmed the click. Hints, warnings and an email still
sending also wore the success check. The noise buried the notices that matter.

## Root cause

No rule said when a success toast belongs, so each feature added one by
default, often from a shared `onSuccess` or `notifyInfo` callback that also
carried hints and warnings.

## Fix

An audit (MACRO-7064) decided per toast whether to remove, keep or change it.
This PR removes the toasts the screen already confirms, keeps those whose
result is off screen or that offer Undo or Open, moves hints and warnings to
`toast.alert`, and shows a send in progress with the new `toast.loading`.

## How it was found

Code reading: an audit of every success toast in the web app.

## Prevention

`.agents/rules/web/ui.md` says when a success toast belongs and prefers none
when in doubt. Not mechanically checkable: whether the screen already shows a
result needs judgment.

## Prior art

- #12916 closed menus on copy and dropped their copy toasts
  (`2026-12-03-pr12916-close-menus-on-copy-and-check-standalone-copy.md`).
- #3996 shortened the inbox-connected toast
  (`2026-06-11-pr3996-remove-refresh-subtext-from-inbox-connected-toast.md`).
