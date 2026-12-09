---
pr: 330
title: "fix(web): align loading skeletons with their views"
date: 2026-12-08
area: "web"
crates:
  - "web"
paths:
  - "apps/web/docs/design-system-reference.md"
  - "apps/web/src/components/ui/components/Skeleton.docs.tsx"
  - "apps/web/src/components/ui/components/Skeleton.tsx"
  - "apps/web/src/components/view-shell/ViewSkeleton.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionSkeleton.tsx"
  - "apps/web/src/features/block-agent/ui/TranscriptSkeleton.tsx"
  - "apps/web/src/features/block-channel/definition.ts"
  - "apps/web/src/features/block-chat/component/chat-skeleton.tsx"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/block-database/component/database-block-skeleton.tsx"
  - "apps/web/src/features/block-email/component/email-thread-skeleton.tsx"
  - "apps/web/src/features/block-md/component/MarkdownDocument.tsx"
  - "apps/web/src/features/block-md/component/MarkdownSkeleton.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/wide-mode.ts"
  - "apps/web/src/features/block-project/component/project-block-skeleton.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/ChannelLoading.tsx"
  - "apps/web/src/features/channel/Input/ChannelInputContainer.tsx"
  - "apps/web/src/features/channel/StandaloneThread/Root.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelThreadsView.tsx"
  - "apps/web/src/features/database/components/database-load-state.tsx"
  - "apps/web/src/features/database/components/database-table-layout.ts"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/drive-view/components/file-detail-skeleton.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/email-view/email-view-skeleton.tsx"
  - "apps/web/src/features/external-chat/external-chat-entry.tsx"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/settings/components/settings-skeletons.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/tasks-skeleton.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-skeleton.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/routes/app-router-view.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
  - "postmortems/2026/2026-12-08-pr330-align-loading-skeletons-with-their-views.md"
severity: user-facing
source: written
---

# fix(web): align loading skeletons with their views

[#330](https://github.com/macro-inc/macro-internal/pull/330).

## Symptom

Channel placeholders filled the pane and reserved a tall composer, then
jumped to a centered column and compact composer when messages loaded.
Other views changed gutters or row sizes when their skeletons cleared.

## Root cause

The unified presets in #14127 kept independent layout dimensions. Several
route fallbacks were also outside the padding of the loaded body.

## Fix

Reuse loaded view wrappers and dimensions where available. Use fewer and
shorter bars. Stop the shimmer after one sweep so a long load stops repainting.

## How it was found

A visual report prompted a comparison of loading and loaded layouts, followed
by a Chromium paint trace of the shared shimmer.

## Prevention

Shared layout metrics keep the two states in step. Chromium comparisons
checked the before, after, and loaded states with synthetic data. No new
permanent browser test was added for the placeholder styling.

## Prior art

- [#14220](https://github.com/macro-inc/macro/pull/14220) shares ribbon dimensions between the editor and its loading state.
- [#12939](https://github.com/macro-inc/macro/pull/12939) preserves the loaded composer's frame while an email draft loads.
