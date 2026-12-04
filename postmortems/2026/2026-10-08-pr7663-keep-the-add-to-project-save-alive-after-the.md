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
source: enriched
---

# fix(projects): keep the Add to project save alive after the picker closes

[#7663](https://github.com/macro-inc/macro/pull/7663), merged 2026-10-08.

## Symptom

Adding a task to a project from its row could display a permission error even when the user owned both items.

## Root cause

`ProjectPicker.assign` closed the picker before executing the save, disposing the `createUrqlMutation` observer. The observer then rejected execution before the request reached the server.

## Fix

`mutation-observer.ts` lets an already requested mutation execute after its UI owner is destroyed. The save can complete after the project picker closes.

## How it was found

The reported failure had no matching denial in document storage service logs.

## Prevention

`properties/graphql/entity.test.ts` exercises the closed editor save, and `create-urql-mutation.test.tsx` checks execution during owner teardown.

## Prior art

None found.
