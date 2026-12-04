---
pr: 8525
title: "fix(projects): retarget an open project instead of mounting a second pane"
date: 2026-10-22
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/projects/open-project.test.ts"
  - "apps/web/src/features/projects/open-project.ts"
  - "apps/web/src/features/projects/project-attachment.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.tsx"
severity: user-facing
source: enriched
---

# fix(projects): retarget an open project instead of mounting a second pane

[#8525](https://github.com/macro-inc/macro/pull/8525), merged 2026-10-22.

## Symptom

Opening a comment on a project that was already on screen could leave an extra pane stuck on Loading project.

## Root cause

The legacy `initiative-view` route mounted a redirect component separate from the open project's claimed split.

## Fix

Build Tasks-hosted `initiative` content in `projects/open-project.ts` and use its project identity to find and retarget the open split. Route project reply targets through the same helper.

## How it was found

_not recorded_

## Prevention

`projects/open-project.test.ts`, `project-attachment.test.tsx`, and `ReplyTarget.test.tsx` cover native project identity and target routing.

## Prior art

- [#8480](https://github.com/macro-inc/macro/pull/8480): Added the References comment entry point that encountered the shim.
