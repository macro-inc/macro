---
pr: 8221
title: "fix(web): stop unknown service variants crashing exhaustive matches"
date: 2026-10-21
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/architecture.md"
  - ".agents/rules/web/libraries.md"
  - "apps/web/src/features/access-requests/queries/source.ts"
  - "apps/web/src/features/block-database/core/native-mentions.ts"
  - "apps/web/src/features/block-database/core/webhook-example.ts"
  - "apps/web/src/features/block-database/queries/column-casts.test.tsx"
  - "apps/web/src/features/block-database/queries/column-casts.ts"
  - "apps/web/src/features/block-database/queries/rename-database.test.ts"
  - "apps/web/src/features/block-database/queries/rename-database.ts"
  - "apps/web/src/features/block-database/queries/trash-database.test.ts"
  - "apps/web/src/features/block-database/queries/trash-database.ts"
  - "apps/web/src/features/block-fig/components/publish-dialog.tsx"
  - "apps/web/src/features/block-form/components/respond/respond-screens.tsx"
  - "apps/web/src/features/block-form/core/answers.ts"
  - "apps/web/src/features/block-form/core/gate-evaluation.ts"
  - "apps/web/src/features/block-form/core/question-types.ts"
  - "apps/web/src/features/block-form/form-condition-editor.tsx"
  - "apps/web/src/features/block-form/form-pickers.tsx"
  - "apps/web/src/features/block-form/queries/form-collaboration.ts"
  - "apps/web/src/features/block-form/queries/form-detail.test.ts"
  - "apps/web/src/features/block-form/queries/form-detail.ts"
  - "apps/web/src/features/block-form/queries/form-layout-collaboration.ts"
  - "apps/web/src/features/block-form/queries/form-publication.test.ts"
  - "apps/web/src/features/block-form/queries/form-publication.ts"
  - "apps/web/src/features/block-form/queries/form-sources.test.ts"
  - "apps/web/src/features/block-form/queries/form-sources.ts"
  - "apps/web/src/features/block-form/queries/table-columns.ts"
  - "apps/web/src/features/block-md/queries/markdown-document.ts"
  - "apps/web/src/features/block-spreadsheet/workers/calculation.worker.ts"
  - "apps/web/src/features/channel/Call/native-call-lifecycle.ts"
  - "apps/web/src/features/channel/use-message-participants.ts"
  - "apps/web/src/features/channels-view/queries/channel-search-source.ts"
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/crm/queries/pipeline-data.ts"
  - "apps/web/src/features/crm/queries/pipeline-entries.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-entries.ts"
  - "apps/web/src/features/crm/queries/record-items.ts"
  - "apps/web/src/features/database-query/core/answer-cell.ts"
  - "apps/web/src/features/database-query/queries/app-query-source.ts"
  - "apps/web/src/features/database/components/database-mention-label.tsx"
  - "apps/web/src/features/database/core/board-input.ts"
  - "apps/web/src/features/database/core/cell-ops.ts"
  - "apps/web/src/features/database/core/formula.ts"
  - "apps/web/src/features/database/core/view-query.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-description-helpers.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-icon.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/entity/utils/notification.ts"
  - "apps/web/src/features/entity/utils/shared.ts"
  - "apps/web/src/features/gtm-invite/InviteWelcome.tsx"
  - "apps/web/src/features/gtm-invite/core/invite-link.ts"
  - "apps/web/src/features/home/queries/home-item-filter.ts"
  - "apps/web/src/features/home/queries/home-query.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/work-feed/queries/decode.test.ts"
  - "apps/web/src/features/home/work-feed/queries/decode.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/notification-resolvers.ts"
  - "apps/web/src/features/notifications/notification-state.ts"
  - "apps/web/src/features/notifications/types.ts"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/hooks/useEntitiesForProperty.ts"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/entityUtils.test.ts"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/utils/entityConversion.test.ts"
  - "apps/web/src/features/property/utils/entityConversion.ts"
  - "apps/web/src/features/property/utils/typeGuards.ts"
  - "apps/web/src/features/routines/queries/routine-trigger-mapping.ts"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/connections/slack-channel-import/model.ts"
  - "apps/web/src/features/slack-import/components/import-ui.tsx"
  - "apps/web/src/lib/core/agent-fold/fold.worker.test.ts"
  - "apps/web/src/lib/core/agent-fold/fold.worker.ts"
  - "apps/web/src/lib/core/ai-engine/ai.worker.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadActivity.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ReadChannel.tsx"
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/presentation.ts"
  - "apps/web/src/lib/core/docx-engine/docx.worker.ts"
  - "apps/web/src/lib/core/fig-engine/fig.worker.ts"
  - "apps/web/src/lib/core/pptx-engine/pptx.worker.ts"
  - "apps/web/src/lib/core/psd-engine/psd.worker.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/queries/database-sql/graphql-source.test.ts"
paths_total: 143
severity: user-facing
source: backfilled
---

# fix(web): stop unknown service variants crashing exhaustive matches

[#8221](https://github.com/macro-inc/macro/pull/8221), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

A bare ts-pattern `.exhaustive()` is only a compile-time check: at runtime it throws `NonExhaustiveError` on any value outside the union. When the value comes from another service, or from an app version that is older or newer than this one, a new variant crashes the view that rendered it.

The latest case: opening the property editor's entity picker while quick access contains an agent session threw `Pattern matching error: no pattern matches value "AGENT_SESSION"`.
- `getEntityType` upper-cased every entity type and cast it with `as EntityType`, so `agent_session` became `'AGENT_SESSION'` (and `call` became `'CALL'`, `form` became `'FORM'`).
- The properties service has none of those types, so `entityTypeToItemType`'s `.exhaustive()` threw while rendering the row icon.

## Fix

```
before: wire value --as EntityType--> match().exhaustive()   -> throws on unknown
after:  wire value --parse/validate--> match().exhaustive(fb) -> fallback on unknown
```

`.exhaustive(handler)` keeps the compile-time exhaustiveness check but calls `handler(input)` instead of throwing.
- Read paths fall back to an empty or unknown value.
- Write paths and request handlers fail the operation instead of sending or reporting a default: a rejected mutation, a thrown error inside an existing catch, or an `ok: false` reply.
- Matches on closed, client-built values keep the bare form.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/queries/column-casts.test.tsx`
- `apps/web/src/features/block-database/queries/rename-database.test.ts`
- `apps/web/src/features/block-database/queries/trash-database.test.ts`
- `apps/web/src/features/block-form/queries/form-detail.test.ts`
- `apps/web/src/features/block-form/queries/form-publication.test.ts`
- `apps/web/src/features/block-form/queries/form-sources.test.ts`
- `apps/web/src/features/crm/queries/pipeline-data.test.tsx`
- `apps/web/src/features/crm/queries/pipeline-entries.test.ts`
- `apps/web/src/features/home/work-feed/queries/decode.test.ts`
- `apps/web/src/features/property/editors/selectors/entityUtils.test.ts`
- `apps/web/src/features/property/utils/entityConversion.test.ts`
- `apps/web/src/lib/core/agent-fold/fold.worker.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`
- `apps/web/src/lib/graphql-cache/worker/worker-core.test.ts`
- `apps/web/src/lib/queries/database-sql/graphql-source.test.ts`

## Prior art

_not recorded_
