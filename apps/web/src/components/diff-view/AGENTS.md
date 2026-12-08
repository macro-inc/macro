# Shared diff view

How the stack, windowing, and reveal queue work: [README.md](README.md).

## Scope

- Owns: `captured-diff-excerpt.ts` crops and rebases one captured hunk;
  `DiffExcerpt` renders a bounded read-only excerpt with caller-provided
  labels and file action.
- Not here: PR path, line, side, and ambiguous-anchor matching →
  `features/block-pr/primitives/pr-comment-diff.ts`.

## Gotchas

- Pass Pierre's `Virtualizer` only to diffs that `needsLineWindowing`; it
  re-measures every connected file on each resize, so short diffs thrash layout
  on large stacks.
- `Stack` releases far bodies: state a body must keep across scrolling lives in
  the host's model or relies on the press/focus pin in `create-diff-reveal.ts`.
- `DiffExcerpt` sets `data-pager-swipe-ignore` so the interactive diff stays
  out of Pager swipes.
- Preserve `DiffView` and agent-session defaults when adding excerpt behavior.
