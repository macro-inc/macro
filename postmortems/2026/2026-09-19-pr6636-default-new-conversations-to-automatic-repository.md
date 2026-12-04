---
pr: 6636
title: "fix(agents): default new conversations to Automatic repository"
date: 2026-09-19
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/core/repository.test.ts"
  - "apps/web/src/features/agents-view/core/repository.ts"
  - "apps/web/src/features/agents-view/primitives/recent-repositories.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.test.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): default new conversations to Automatic repository

[#6636](https://github.com/macro-inc/macro/pull/6636), merged 2026-09-19.

## Symptom

New coding conversations preselected a recent repository. The picker could also offer repositories absent from the permitted listing.

## Root cause

In `NewChatPage.tsx`, the repository signal used a recent as its initial value. Repository ordering and typed input could add entries outside the listing.

## Fix

New conversations start on Automatic. `repository.ts` limits recents to listed repositories, and `RepositoryPicker.tsx` filters the listing without synthesizing a typed repository.

## How it was found

_not recorded_

## Prevention

`repository.test.ts`, `RepositoryPicker.test.tsx`, and `NewChatPage.test.tsx` cover listed recents, allowed choices, and the default.

## Prior art

- [#6562](https://github.com/macro-inc/macro/pull/6562): Updated the composer to honor the selected repository.
