---
pr: 9034
title: "fix(web): build cached query callbacks at module scope"
date: 2026-10-29
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/data.md"
  - "apps/web/src/features/block-database/queries/column-casts.ts"
  - "apps/web/src/features/block-database/queries/starter-database.test.ts"
  - "apps/web/src/features/block-database/queries/starter-database.ts"
  - "apps/web/src/features/block-database/queries/views.ts"
  - "apps/web/src/features/block-database/queries/webhooks.ts"
  - "apps/web/src/features/block-pr/queries/pr-links-query.ts"
  - "apps/web/src/features/calendar/availability/use-availability-ranges.ts"
  - "apps/web/src/features/calendar/queries/event-replacement-source.ts"
  - "apps/web/src/features/crm/queries/contact-suggestions.ts"
  - "apps/web/src/features/crm/queries/pipeline-views.ts"
  - "apps/web/src/features/crm/queries/pipelines.ts"
  - "apps/web/src/features/database-query/queries/app-query-source.ts"
  - "apps/web/src/features/database/queries/api-source.ts"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/src/features/email-message/queries/message-operation.ts"
  - "apps/web/src/features/reviews-view/queries/use-reviews-facets-query.ts"
  - "apps/web/src/features/routines/queries/routines.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/settings/queries/inbox-settings-operations.ts"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.tsx"
  - "apps/web/src/lib/queries/agent-session/pull-requests.ts"
  - "apps/web/src/lib/queries/agent-session/warm.ts"
  - "apps/web/src/lib/queries/agents/agent-api-key.ts"
  - "apps/web/src/lib/queries/agents/capabilities.ts"
  - "apps/web/src/lib/queries/agents/coding-preferences.ts"
  - "apps/web/src/lib/queries/auth/ai-billing.ts"
  - "apps/web/src/lib/queries/bots/profiles.ts"
  - "apps/web/src/lib/queries/calendar/invitations.ts"
  - "apps/web/src/lib/queries/calendar/team.ts"
  - "apps/web/src/lib/queries/call/meetings.ts"
  - "apps/web/src/lib/queries/email/scheduled.ts"
  - "apps/web/src/lib/queries/github-stars.ts"
  - "apps/web/src/lib/queries/import.ts"
  - "apps/web/src/lib/queries/reminders/email-collection.ts"
  - "apps/web/src/lib/queries/storage/database-queries.ts"
  - "apps/web/src/lib/queries/storage/document-metadata.ts"
  - "apps/web/src/lib/queries/storage/forms.ts"
  - "apps/web/src/lib/queries/storage/github-pull-request-changes.ts"
  - "rules/ast-grep/ts-no-inline-query-callbacks.yml"
  - "rules/ast-grep/tsx-no-inline-query-callbacks.yml"
severity: user-facing
source: enriched
---

# fix(web): build cached query callbacks at module scope

[#9034](https://github.com/macro-inc/macro/pull/9034), merged 2026-10-29.

## Symptom

On iOS, closed views could remain in memory until WebContent exceeded its limit.

## Root cause

TanStack Query retained the last observer options, and callbacks declared inside hooks retained the Solid owner, accessors, and detached DOM through their closure.

## Fix

Build cached query callbacks in module-scope option factories and pass resolved inputs into them. Migrate the remaining query sites and add a rule against inline cached callbacks.

## How it was found

iOS heap tracing for the earlier fix identified query options retaining closed views.

## Prevention

The TS and TSX `no-inline-query-callbacks` rules under `rules/ast-grep/` flag inline query callbacks. `block-database/queries/starter-database.test.ts` covers the changed provisioning path.

## Prior art

- [#9020](https://github.com/macro-inc/macro/pull/9020): Fixed the initial retention sites identified by heap tracing.
