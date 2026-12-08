# suggestions

The desktop-only For you page (`/app/for-you`) over the suggestion feed
(`crates/ai/suggestions/suggestions`). Gate every entry point with
`useSuggestionsFlag` (always false on touch). Not here: routine suggestion
wording and saving (`features/routine-suggestions`), onboarding generation
(`features/onboarding`).

## Start here

- `primitives/feed.ts`: rows, actions, optimistic dismiss and undo, focus.
- `queries/suggestions-source.ts` + `queries/generation.ts`: feed reads,
  write-followed reads, and bounded polling.
- `suggestion-actions.ts`: For you's bridge to splits, routines, and the
  composer, which gets a prompt after its items' chips (`composerDraft`).
- `draft-origin.tsx`: the email footer tying a drafted reply to its suggestion.

## Gotchas

- Running is the approval: a run with external side effects leads its line and
  dialog card with `sends`, so truncation never hides it. Taking one up goes
  through `suggestion-dialog.tsx`, never an inline button.
- Never derive `status`, order, `isNew`, `result`, `waitingSince`, or routine
  wording client-side. Leaving calls the source's `viewed` (`keepalive` on
  `pagehide`).
- Accept and Mark done send the snapshot shown when pressed (its `updatedAt`),
  not the live row: a 409 returns fresh text. Check the signed-in account
  before applying accept or regenerate answers.
- Dismiss holds the row for the visit (`core/hold.ts`); Undo calls `/restore`.
  Never cancel feed reads on restore (`followReplacingReads`). Run actions
  after `onCloseAutoFocus`, so closing never steals focus from Undo.
- Feed reads happen on open, after each write, while a run or generation is
  under way, and on mail draft changes (`@queries/email/draft-lifecycle-events`,
  decided by `draftChangeEffect`). Add no other polling;
  `queries/polling.test.tsx` pins the cadence.
- Key rows by suggestion ID (`<Key>`) and menu items by `<Index>`, so refreshes
  keep focus.
- When another split shows For you (`paneShowing`), open without
  `preferNewSplit` and call `focusShownPane`.
