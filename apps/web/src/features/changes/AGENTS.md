# Shared Changes viewer

Reusable changes controller and the agent-session sliding pane. Read
[`README.md`](README.md) first: host contracts, layout ownership, and
animation and drawer lifetimes.

## Scope

- `changes.tsx` exports the provider and pane; `agent-session-changes.tsx` is
  the production adapter; hosts inject capabilities through
  `context/changes-context.ts`.
- PR-only Overview/Changes tabs belong to `features/block-pr`; don't change
  the agent-session pane to implement PR-only layout.
- Diff rendering and annotations stay in `src/components/diff-view`.

## Gotchas

- Keep host scope keys stable so layout, collapse choices, and notes stay
  isolated.
- Preserve displayed patches and diff owners through pane exit and layout
  changes.
- Never infer missing GitHub totals from captured patch totals.
- `createPaneViewState` pushes history by default; only hosts with in-page
  tabs (phone PRs) pass `'replace'`.

## Checks

- From `apps/web`: `bun run test -- src/features/changes src/features/block-pr`
