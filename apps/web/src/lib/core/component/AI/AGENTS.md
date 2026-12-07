# AI chat

Legacy AI chat and shared AI-composer behavior. Home and Agents also use these
primitives; agent-session runtime behavior stays in `features/block-agent`.

## Item drops

- Every AI composer takes app-item drops through
  `primitives/create-composer-item-drop.ts`; native file uploads stay separate.
- Register the visible composer surface, not its editor namespace, so
  simultaneous composers stay independent targets.
- Pass a lazy editor accessor and wire the primitive's `onConnect` to
  `MarkdownShell.onConnect`; loading or detached editors reject drops without
  touching builder getters.
- Append drop context at the draft end whatever the caret; keep the source
  selection and reject unknown block names.
- Disabled, read-only, and dictation surfaces never accept drops.

## Calendar drafts

Keep the desktop calendar draft composer on menu-surface at Layer depth 3; retain the mobile inline Card frame instead of adding a floating shadow or composer-specific outline.

## Checks

From `apps/web`: `bun run test src/lib/core/component/AI`.
