# suggestions

## What it is

The desktop-only **For you** page (`/app/for-you`) over the user's suggestion
feed (`crates/suggestions`), gated behind `enable-suggestions`. Home stays the
composer alone.

## Start here

- `core/suggestion.ts` + `core/lists.ts` + `core/topics.ts` + `core/hold.ts`:
  feed model, list/section grouping (`area:*` topics), and visit-scoped settled
  row holding.
- `primitives/feed.ts`: row lists, actions, optimistic dismiss/undo, and focus
  handoff.
- `queries/suggestions-source.ts` + `queries/generation.ts`: feed reads,
  write-followed reads, and bounded polling.
- `route-views.tsx` + `views/for-you-view.tsx`: production composition and
  sidebar/list layout.
- `suggestion-actions.ts`: sole bridge to splits, composer, and routine
  suggestions.
- `draft-origin.tsx`: email-thread footer linking a drafted reply back to its
  suggestion (Rewrite calls `onRewrite` so the reply re-reads its draft after the agent turn).

## Scope & boundaries

- Owns: `/app/for-you` route, sidebar entry, and email draft-origin footer.
- Not here: routine suggestion wording/saving → `features/routine-suggestions`;
  initial onboarding generation → `features/onboarding`.
- Gate every entry point with `useSuggestionsFlag` (always false on touch).

## Gotchas

- **Run is the approval:** Background suggestions have no separate approval
  step; any run with external side effects must lead its line and dialog card
  with `sends` so truncation never hides it. Taking up a suggestion goes
  through `suggestion-dialog.tsx`, never an inline button on a waiting row.
- **Server is authoritative:** Never derive `status`, feed order, `isNew`,
  `result`, `waitingSince`, or routine wording client-side. Leaving the page
  calls `POST /suggestions/viewed` (also `keepalive` on `pagehide`).
- **Stale-version protection:** Accept and Mark done must pass the `suggestion`
  snapshot shown when pressed (sending its `updatedAt`), not the live row after
  dialog close — a 409 returns fresh text so users never act on unseen changes.
  Compare signed-in account before applying accept/regenerate answers.
- **Dismissal, undo & read ordering:** Dismiss drops the row optimistically and
  keeps it held during the visit (`core/hold.ts`); Undo calls `/restore`
  (routine suggestions have no Undo). Never cancel feed reads on restore
  (`followReplacingReads` serializes concurrent write reads). Wait for dialog/menu
  `onCloseAutoFocus` before running actions so closing does not steal focus back
  from Undo.
- **Bounded polling:** `queries/generation.ts` polls every 3 s only while
  generating, and feed polls every 10 s only while a run/generation is active
  (`queries/polling.test.tsx` pins these bounds). `queries/draft-origin.ts`
  never polls.
- **Solid keying:** Key rows by suggestion ID (`<Key>`), never by rebuilt
  objects, and keep menu items keyed by `<Index>` so refreshes preserve focus.
- **Drafted by Macro split focus:** When another split already shows For you
  (`paneShowing`), open without `preferNewSplit` and call `focusShownPane` so
  the existing split receives keyboard focus instead of updating in the background.
  A linked suggestion row also takes keyboard focus (`data-suggestion-press`)
  once the For you split is active and shown, unless the user focused inside
  the split meanwhile (the split wrapper itself holding focus doesn't count).

## Checks

From `apps/web`:

- `bun run test src/features/suggestions`
- `bunx playwright test --config src/features/suggestions/browser-test/playwright.config.ts`

## Related

- Backend: `crates/suggestions/AGENTS.md` · Routine suggestions:
  `docs/runbooks/routine-suggestions.md`
