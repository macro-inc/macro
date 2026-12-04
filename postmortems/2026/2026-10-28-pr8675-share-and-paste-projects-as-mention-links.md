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
source: backfilled
---

# fix(projects): share and paste projects as mention links

[#8675](https://github.com/macro-inc/macro/pull/8675), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Pasting a project's share link into a markdown editor left a raw URL instead of a project mention. Share, Copy Link, and open-in-new-tab all copied `/app/component/initiative-view~<id>~overview`. That path only matches the catch-all `legacy-content` route, which had no `toReference`, so the paste resolver couldn't map it to an entity.

## Fix

- `routes.ts`: `legacyContentRoute` gets a `toReference`. A `component/initiative-view~…` pane resolves to an `initiative` reference through `parseProjectRoute`, and any other legacy `type/id` pane resolves through the existing UUID/block check. Links that were already shared now paste as the same project mention the `@` menu inserts. A link to a project discussion stays a link, because a project mention opens the project and can't carry the discussion target.
- `ShareButton.tsx`, `next-soup/utils.ts`, `projects.tsx`, `project-detail.tsx`: Share, open-in-new-tab, and Copy Link in the project title and Projects row menus now use `/app/initiative/<id>`, the same short form other blocks use. The paste parser already recognizes it, and the router already redirects it to `/tasks/projects/<id>/overview`.
- Tests in `legacy-route.test.ts` cover pasting legacy and multi-pane project links, discussion links staying links, the `/app/initiative/<id>` redirect into Tasks, and other links that stay links.
- Docs: updated the project URL entries in `docs/agent-guide/tasks.md` and `navigation.md`.

Both link forms pasted into a markdown document:

[Old and new project links pasted as project mentions](https://cursor.com/agents/bc-cc41a93c-52db-41ad-86b9-f111b8f4175e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fv4-08-after-new-paste.png)

Copy Share Link on a project now copies `/app/initiative/<id>`:

[Project copy share link](https://cursor.com/agents/bc-cc41a93c-52db-41ad-86b9-f111b8f4175e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fv4-02-after-copy.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_
