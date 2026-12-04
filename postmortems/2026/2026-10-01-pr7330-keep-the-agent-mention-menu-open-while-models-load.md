---
pr: 7330
title: "fix(web): keep the agent mention menu open while models load"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/queries/composer-models.test.ts"
  - "apps/web/src/features/agents-view/queries/composer-models.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/block-automation/component/AutomationComposer.test.tsx"
  - "apps/web/src/features/block-automation/views/routine-execution-picker.test.tsx"
severity: user-facing
source: backfilled
---

# fix(web): keep the agent mention menu open while models load

[#7330](https://github.com/macro-inc/macro/pull/7330), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pressing `g a` and typing an `@mention` opened the mention menu, then closed it when model discovery settled.

The agents composer sits under a `<Suspense>` boundary. Its model catalog was loaded with `useQueries`, whose `data` field is a Solid resource. Reading that field suspends on every update, including the update that marks discovery successful. Suspense detaches the editor, which destroys the inline `@` trigger and closes the menu. This only shows up if you start typing before discovery finishes.

The catalog now uses `useQuery`. That hook does not suspend once `data` is present, and the composer still skips the read until `isSuccess`.

## How it was found

_not recorded_

## Prevention

- [x] `vitest` for composer model discovery, the new-chat page, the routine execution picker, and the automation composer (54 tests)
- [x] Biome on the changed files
- [ ] In the app: `g a`, immediately type `@` into the composer, and confirm the mention menu stays open while the model label finishes loading



<div><a href="https://cursor.com/agents/bc-2f2040f7-b0be-46c8-98fa-eba3aa072717?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2f2040f7-b0be-46c8-98fa-eba3aa072717&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
