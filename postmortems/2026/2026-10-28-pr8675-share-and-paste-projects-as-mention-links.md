---
pr: 8675
title: "fix(projects): share and paste projects as mention links"
date: 2026-10-28
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): share and paste projects as mention links

[#8675](https://github.com/macro-inc/macro/pull/8675), merged 2026-10-28.

## Symptom

Pasting a project's shared URL into a Markdown editor left a raw link instead of a project mention.

## Root cause

Share and Copy Link generated a legacy component path. The catch-all `legacyContentRoute` had no `toReference` to resolve that path as a project.

## Fix

`routes.ts` resolves legacy project overview paths as initiative references and leaves discussion links as ordinary links. The project menus and `ShareButton.tsx` now generate the short entity path.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts` covers legacy and short project links and the discussion exception. `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` checks the share link.

## Prior art

None found.
