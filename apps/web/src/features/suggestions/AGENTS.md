# suggestions

The desktop-only For you page (`/app/for-you`) over the suggestion feed
(`crates/suggestions`). Gate every entry point with `useSuggestionsFlag`
(always false on touch). Not here: routine suggestion wording and saving
(`features/routine-suggestions`), onboarding generation (`features/onboarding`).

## Start here

- `core/`: feed model, list and section grouping, visit-scoped row holds.
- `primitives/feed.ts`: rows, actions, optimistic dismiss and undo, focus.
- `queries/suggestions-source.ts` + `queries/generation.ts`: feed reads,
  write-followed reads, and bounded polling.
- `suggestion-actions.ts`: the only bridge to splits, composer, and routines.
- `draft-origin.tsx`: the email footer linking a drafted reply to its
  suggestion.

## Gotchas

- Running is the approval: a run with external side effects leads its line and
  dialog card with `sends`, so truncation never hides it. Taking one up goes
  through `suggestion-dialog.tsx`, never an inline button.
- Never derive `status`, order, `isNew`, `result`, `waitingSince`, or routine
  wording client-side. Leaving calls `POST /suggestions/viewed` (`keepalive`
  on `pagehide`).
- Accept and Mark done send the snapshot shown when pressed (its `updatedAt`),
  not the live row: a 409 returns fresh text. Check the signed-in account
  before applying accept or regenerate answers.
- Open chat and Edit in chat type a mention chip for each item the prompt is
  about (`composerDraft`; sessions and outside chats have none), then the
  prompt, so "the attached thread" reaches the agent in every composer mode.
  Open chat reads the items' previews while the server accepts; one not read
  within 1.5 s is attached by id, and nothing opens if the account changed
  meanwhile.
- Dismiss holds the row for the visit (`core/hold.ts`); Undo calls `/restore`.
  Never cancel feed reads on restore (`followReplacingReads`). Run actions
  after `onCloseAutoFocus`, so closing never steals focus from Undo.
- The feed is read when For you opens (`refetchOnMount: 'always'`), after each
  write, every 10 s while a run or generation is under way, and once when one
  ends; `queries/generation.ts` polls every 3 s only while generating.
- Mail draft changes (`@queries/email/draft-lifecycle-events`) reach it: a
  linked draft deleted or sent leaves its card at once, then the feed is read
  (not for a delete still queued behind a write). A card still open after that
  is read again 10 s later, and an Undo of a send reads again.
  `draftChangeEffect` decides; nothing else polls (`queries/polling.test.tsx`).
- Key rows by suggestion ID (`<Key>`) and menu items by `<Index>`, so refreshes
  keep focus.
- When another split shows For you (`paneShowing`), open without
  `preferNewSplit` and call `focusShownPane`.

## Checks

From `apps/web`:

- `bun run test src/features/suggestions`
- `bunx playwright test --config src/features/suggestions/browser-test/playwright.config.ts`
