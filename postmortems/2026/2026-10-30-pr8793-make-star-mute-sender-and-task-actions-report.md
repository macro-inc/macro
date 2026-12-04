---
pr: 8793
title: "fix: make star, mute, sender and task actions report what happened"
date: 2026-10-30
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/core/thread-keyboard.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/tests/fixtures.ts"
  - "apps/web/src/features/email-thread/thread-action-adapter.tsx"
  - "apps/web/src/features/next-soup/actions/make-favorite-action.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-favorite-action.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/features/task-composer/primitives/taskCreatedToast.test.ts"
  - "apps/web/src/features/task-composer/primitives/taskCreatedToast.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "apps/web/src/lib/queries/favorites/favorites.test.tsx"
  - "apps/web/src/lib/queries/favorites/favorites.ts"
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/queries/favorites/graphql.ts"
  - "apps/web/src/lib/queries/notification/tests/unsubscribes.test.tsx"
  - "apps/web/src/lib/queries/notification/unsubscribes.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix: make star, mute, sender and task actions report what happened

[#8793](https://github.com/macro-inc/macro/pull/8793), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Outlook QA found four entity actions that report the wrong outcome or nothing at all.

- A star queued while offline toasts that it was saved.
- An offline mute waits in memory until the app is back online. It never toasts, ignores a second press that would undo it, and is lost if the tab closes first.
- Sender → Noise on a thread the viewer sent alone does nothing and says nothing. In a linked inbox whose address differs from the login, it files the viewer's own address.
- The Task created toast waits on the clipboard write, so a slow or denied write delays or hides it.

Gmail shares these paths, so it gets the same fixes.

## Fix

GraphQL favorite writes now return whether the write committed or is still queued. The favorite action turns a queued write into a "waiting to sync" alert instead of a success toast.

REST favorite toggles and mute now run with `networkMode: 'always'`. An offline write fails and rolls back right away. It no longer pauses in memory, where it would be lost if the tab closed and would ignore a repeat press.

The sender actions read a new `canActOnSender` accessor. It is false when no sender other than the viewer exists, counting both the thread's own inbox address and the login address as the viewer, and stays false until the inbox address is known. The thread menu and the hotkey commands use it as their condition, so the actions are hidden where they can't apply. This follows the existing rule for the done toggle on send-only threads.

The task toast now shows as soon as the server returns. The link copy runs in the background and ignores a denied write.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/tests/fixtures.ts`
- `apps/web/src/features/next-soup/actions/make-favorite-action.test.tsx`
- `apps/web/src/features/task-composer/primitives/taskCreatedToast.test.ts`
- `apps/web/src/lib/queries/favorites/favorites.test.tsx`
- `apps/web/src/lib/queries/favorites/graphql.test.tsx`
- `apps/web/src/lib/queries/notification/tests/unsubscribes.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/graphql-favorites.test.ts`

## Prior art

_not recorded_
