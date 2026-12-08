---
pr: 10002
title: "fix(toasts): clarify actions and standardize notification layouts"
date: 2026-11-06
area: "toasts"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
  - "apps/web/src/components/ui/components/Toast.docs.tsx"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/GithubReauthenticationPrompt.tsx"
  - "apps/web/src/features/auth/GmailReauthenticationPrompt.tsx"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/document-database.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/calendar/hooks/create-guest-invite-controller.ts"
  - "apps/web/src/features/channel/Call/FullScreenCallPrompt.tsx"
  - "apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx"
  - "apps/web/src/features/drive-view/folder-compose-view.tsx"
  - "apps/web/src/features/drive-view/primitives/folder-composer.ts"
  - "apps/web/src/features/email-compose/browser-test/draft-recovery-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/fixture.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/undo-send.test.ts"
  - "apps/web/src/features/email-compose/undo-send.ts"
  - "apps/web/src/features/email-message/attachment-action-adapter.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/entity/bulk-edit/moved-to-folder-toast.test.ts"
  - "apps/web/src/features/entity/bulk-edit/moved-to-folder-toast.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/local-runtime/local-runtime-host.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.test.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "apps/web/src/features/projects/project-view.test.tsx"
  - "apps/web/src/features/projects/project-view.tsx"
  - "apps/web/src/features/task-composer/primitives/taskCreatedToast.test.ts"
  - "apps/web/src/features/task-composer/primitives/taskCreatedToast.ts"
  - "apps/web/src/features/ui-gallery/components/DocPage.tsx"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/features/ui-gallery/types.ts"
  - "apps/web/src/features/whatsapp-linked/AGENTS.md"
  - "apps/web/src/features/whatsapp-linked/components/history-import-prompt.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/ChatCompose.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.test.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/mobile/exportAndroidFileWithProgress.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/utils/handleFileUpload.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/external.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
  - "docs/agent-guide/settings.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(toasts): clarify actions and standardize notification layouts

[#10002](https://github.com/macro-inc/macro/pull/10002), merged 2026-11-06.

## Symptom

Toast actions and dismissal controls differed across navigation, undo, setup, and recovery, and details could crowd the actions.

## Root cause

_not recorded_

## Fix

Toast layouts keep simple actions inline and place actions beneath longer details. Desktop undo and navigation notices use close controls, and navigation and recovery notices get clearer action labels. `Toast.docs.tsx` adds examples.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/Toast/Toast.test.tsx` adds toast coverage, and `features/entity/bulk-edit/moved-to-folder-toast.test.ts` updates folder-notice assertions.

## Prior art

None found.
