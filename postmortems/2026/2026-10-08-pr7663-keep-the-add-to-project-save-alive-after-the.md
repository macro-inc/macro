---
pr: 7663
title: "fix(projects): keep the Add to project save alive after the picker closes"
date: 2026-10-08
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/properties/graphql/entity.test.ts"
  - "apps/web/src/lib/urql-solid/create-urql-mutation.test.tsx"
  - "apps/web/src/lib/urql-solid/mutation-observer.ts"
severity: user-facing
source: backfilled
---

# fix(projects): keep the Add to project save alive after the picker closes

[#7663](https://github.com/macro-inc/macro/pull/7663), merged 2026-10-08.

## Symptom

Adding a task to a project through a task row's `Add to project…` always failed with **"Could not set project. You need edit access to the task and the project."** — even when the signed-in user had created both the task and the project.

The message was a red herring. The request never reached the server at all: there is no corresponding denial anywhere in the `document_storage_service` logs for a failed attempt.

## Root cause

`ProjectPicker.assign` deliberately closes the picker before awaiting the save ("Close first like the other property editors; the save settles after"). But the picker is also what *owns* the mutations: `commands = context.createCommands()` runs in the picker's body, so `ProjectPickerPopover`'s `<Show>` unmounting disposes the `createUrqlMutation` observers through `createBaseQuery`'s `onCleanup(() => observer.destroy())`.

`MutationObserver.mutateAsync` then threw `cannot execute a destroyed mutation observer` before issuing anything, and `assignProjectTasks` reported every rejection as the access failure above.

This also explains why the project's own **`Add existing tasks`** button worked: `AddProjectTasks` stays mounted across its save.

## Fix

Destroying an observer now only detaches reactive delivery. An execution requested as its owner tears down still reaches the client and still runs its lifecycle callbacks (`onSettled` is what refreshes the list and invalidates the task's property cache); the reactive state updates were already individually guarded by `!this.destroyed`. TanStack's mutation observer, used one layer up in `project-sources.ts`, already behaves this way, which is why only the urql layer had to change.

## How it was found

_not recorded_

## Prevention

- Reproduced in a browser on the local stack as `user@example.com` with a freshly created project and task, then re-verified after the fix: assigning, clearing, and re-assigning through the right-click route all succeed with no error toast, the Project column shows the project, and the project's Tasks tab lists the task.
- New regression test in `create-urql-mutation.test.tsx` (a mutation requested after its owner is disposed reaches the client and settles) — confirmed it fails against the old `throw`.
- New regression test in `queries/properties/graphql/entity.test.ts` covering the bulk property save actually used by project assignment.
- `bun run test` in `apps/web`: 1518 files, 13375 tests passing.
- `just check` and `bun run check` (TypeScript) pass.

## Prior art

_not recorded_
