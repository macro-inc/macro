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
source: backfilled
---

# fix(web): build cached query callbacks at module scope

[#9034](https://github.com/macro-inc/macro/pull/9034), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

TanStack Query keeps a query's last observer options after the view that set them unmounts. They stay for `gcTime` (10 minutes by default), and indefinitely on a query that other views still observe. A `queryFn`, `select` or `refetchInterval` created inside a hook keeps that hook's scope alive. Through the scope, it keeps the accessors, Solid owner and DOM of the closed view. #9020 fixed the holders found by tracing the heap on iOS, where this memory growth gets WebContent killed for exceeding its memory limit. This PR converts the remaining sites and adds a rule so new ones fail CI.

Many of these callbacks also read the hook's accessors at fetch time, rather than the values in their own query key.

## Fix

Each hook resolves its reactive inputs in the options accessor and passes plain values to a module-scope options factory, as `.agents/rules/web/data.md` already asked:

```
before: useQuery(() => ({ queryKey: k(id()), queryFn: () => get(id()) }))
                                              └ closes over the hook scope
after:  function itemQueryOptions(id: string) { return queryOptions({ ..., queryFn: () => get(id) }) }
        useQuery(() => itemQueryOptions(id()))
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/queries/starter-database.test.ts`

## Prior art

_not recorded_
