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
source: enriched
---

# fix: make star, mute, sender and task actions report what happened

[#8793](https://github.com/macro-inc/macro/pull/8793), merged 2026-10-30.

## Symptom

Offline star and mute actions gave misleading or missing feedback. Sender actions could target the viewer, and a task-created toast could be delayed by clipboard access.

## Root cause

Favorite actions treated queued writes as complete, REST mutations paused offline, sender selection did not account for both viewer addresses, and the task toast awaited the clipboard.

## Fix

Report queued GraphQL favorites as waiting to sync, and have offline REST favorite and mute mutations fail and roll back immediately. Gate sender actions on `canActOnSender` and show the task toast before copying the link.

## How it was found

Outlook QA identified the four action failures.

## Prevention

`apps/web/src/features/next-soup/actions/make-favorite-action.test.tsx` covers queued versus committed favorites.

## Prior art

None found.
