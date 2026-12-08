# Shared diff view

- `captured-diff-excerpt.ts` crops and rebases one captured hunk; PR-specific path, line, side, and ambiguous-anchor matching stays in `features/block-pr/primitives/pr-comment-diff.ts`.
- `DiffExcerpt.tsx` renders a bounded read-only excerpt with caller-provided labels and file action. Its `data-pager-swipe-ignore` attribute excludes the interactive diff from shared Pager admission. The PR timeline places the excerpt between the author header and comment body and owns the fallback file pill.
- Pass Pierre's `Virtualizer` only to diffs that `needsLineWindowing`: it re-measures every connected file on each resize, so connecting short diffs thrashes layout on large stacks.
- `Stack` releases far bodies; state a body must keep across scrolling lives in the host's model or relies on the press/focus pin in `create-diff-reveal.ts`.
- Preserve `DiffView` and agent-session defaults when adding excerpt behavior. Run `bun run test src/components/diff-view` from `apps/web`.
