---
pr: 6889
title: "fix: query memory leaks"
date: 2026-10-08
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.ts"
  - "apps/web/src/features/block-pr/data/queries.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.test.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/block-project/component/Block.tsx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/lists.ts"
  - "apps/web/src/features/crm/queries/saved-views.ts"
  - "apps/web/src/features/crm/queries/team-config.ts"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/features/drive-view/queries/drive-data-source.ts"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/entity/queries/email.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-item-filter.ts"
  - "apps/web/src/features/routines/queries/schedules.ts"
  - "apps/web/src/lib/queries/agent-repositories/branches.ts"
  - "apps/web/src/lib/queries/agent-repositories/repositories.ts"
  - "apps/web/src/lib/queries/agent-session/changes.ts"
  - "apps/web/src/lib/queries/agent-session/mentions.ts"
  - "apps/web/src/lib/queries/agent-session/session.ts"
  - "apps/web/src/lib/queries/agents/agents.ts"
  - "apps/web/src/lib/queries/ai/projection.ts"
  - "apps/web/src/lib/queries/auth/codex.ts"
  - "apps/web/src/lib/queries/auth/cursor-api-key.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/queries/auth/user-name-self.ts"
  - "apps/web/src/lib/queries/blame.ts"
  - "apps/web/src/lib/queries/bots/bots.ts"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/mention-preview.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/team-ooo.ts"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/queries/channel-labels/channel-labels.ts"
  - "apps/web/src/lib/queries/channel/activity.ts"
  - "apps/web/src/lib/queries/channel/channel-bots.ts"
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/queries/channel/picture.ts"
  - "apps/web/src/lib/queries/chat.ts"
  - "apps/web/src/lib/queries/claude-auth/connection.ts"
  - "apps/web/src/lib/queries/cognition/chat-data.ts"
  - "apps/web/src/lib/queries/create-infinite-queries.ts"
  - "apps/web/src/lib/queries/email/backfill.ts"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/favorites/favorites.ts"
  - "apps/web/src/lib/queries/gtm-invite/links.ts"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/import.ts"
  - "apps/web/src/lib/queries/mcp-servers.ts"
  - "apps/web/src/lib/queries/messages/document-messages.ts"
  - "apps/web/src/lib/queries/messages/thread-replies.ts"
  - "apps/web/src/lib/queries/messages/timeline.ts"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
  - "apps/web/src/lib/queries/onboarding.ts"
  - "apps/web/src/lib/queries/preview/preview.ts"
  - "apps/web/src/lib/queries/properties/definitions.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/properties/options.ts"
  - "apps/web/src/lib/queries/properties/tags.ts"
  - "apps/web/src/lib/queries/soup/grouped/create-grouped-soup-queries.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/queries/soup/recently-viewed.ts"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/queries/storage/attachment-references.ts"
  - "apps/web/src/lib/queries/storage/deleted.ts"
  - "apps/web/src/lib/queries/storage/document-metadata.ts"
  - "apps/web/src/lib/queries/storage/github-pull-requests.test.ts"
  - "apps/web/src/lib/queries/storage/github-pull-requests.ts"
  - "apps/web/src/lib/queries/storage/instructions-md.ts"
  - "apps/web/src/lib/queries/storage/project-data.ts"
  - "apps/web/src/lib/queries/storage/projects.ts"
  - "apps/web/src/lib/queries/storage/system-skills.ts"
  - "apps/web/src/lib/queries/storage/task-duplicates.ts"
  - "apps/web/src/lib/queries/storage/team-share.ts"
  - "apps/web/src/lib/queries/storage/team-task.ts"
  - "apps/web/src/lib/queries/sync/document-peers.ts"
  - "apps/web/src/lib/queries/team/invitations.ts"
  - "apps/web/src/lib/queries/team/invites.ts"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "apps/web/src/lib/queries/user-api-keys/user-api-keys.ts"
severity: user-facing
source: "written"
---

# fix: query memory leaks

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#6889](https://github.com/macro-inc/macro/pull/6889), merged 2026-10-08.

## Symptom

Scrolling large channels could cause excessive browser memory growth as unmounted UI stayed alive.

## Root cause

Cached query callbacks created in component scope could retain reactive accessors, Solid owners, and detached DOM through their closure environments.

## Fix

The web query code moves cached callbacks into module-scope query factories that accept resolved IDs and plain data. Reactive inputs are resolved in the observer's options accessor so the cache retains data without retaining the unmounted UI.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx` adds mount coverage. `apps/web/src/lib/queries/storage/github-pull-requests.test.ts` and `soup/items.transport-refetch.test.ts` update query behavior checks.

## Prior art

None found.
