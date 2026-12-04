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
source: backfilled
---

# fix(projects): retarget an open project instead of mounting a second pane

[#8525](https://github.com/macro-inc/macro/pull/8525), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a project through the legacy `initiative-view` component route while that project was already on screen mounted a redirect shim beside it: the shim's navigation landed on the pane holding the project's claim, so the comment was targeted there, but the shim pane stayed on "Loading project". The References comment row from #8480, reply targets to project comments, and the agent prompt origin all hit this.

`openProject` now opens the Tasks-hosted project route as `initiative` content carrying its route and search, so an open project split is found and retargeted to the requested section or comment in place, and a closed project opens once. Reply targets to project comments go through the same helper. Verified on dev with the project open beside the document (retargeted, still two panes) and with the project closed (opens once at the comment).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/open-project.test.ts`
- `apps/web/src/features/projects/project-attachment.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.test.tsx`

## Prior art

_not recorded_
