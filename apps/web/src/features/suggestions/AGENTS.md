# suggestions

## What it is

The For you page (`/app/for-you`), over the person's feed of suggestions
(`crates/agents/suggestions`). Desktop only, behind `enable-suggestions`. Home shows
none of it: its idle pane is the composer alone.

## How it works

- `queries/suggestions-source.ts` reads the feed (`GET /suggestions`: open suggestions and
  those done in the last day) from the scheduler service and decodes it into
  `core/suggestion.ts`. Views only see the `SuggestionsSource` contract in
  `context/`.
- Polling is narrow on purpose. `queries/generation.ts` reads
  `GET /suggestions/generation` once, then every 3 s only while a generation
  runs. The feed is read each time For you opens (`refetchOnMount:
  'always'`, as the Routines list does), again after each write, every 10 s
  while a run or a generation is under way, and once when a generation ends.
  Mail's draft changes (`@queries/email/draft-lifecycle-events`, from this
  tab or another) reach it too: a draft a card links that is deleted or sent
  leaves the card at once, then the feed is read, except for a delete still
  queued behind an earlier write, which the server doesn't have yet. The
  server closes a reply's suggestion from the send's event a moment after
  delivery, so a card still open after that read is read once more 10 s
  later. An Undo of a send that restores a linked draft reads it again.
  `draftChangeEffect` in `core/suggestion.ts` decides each of these.
  Nothing else polls; `queries/polling.test.tsx` holds these numbers.
- `primitives/refresh.ts` and `components/refresh-suggestions.tsx` are the
  header's Refresh control (`POST /suggestions/regenerate`): running while a
  generation runs, "Available at h:mm" during the hourly cooldown (one timer
  ends it), hidden where the server has no status to give.
- `primitives/feed.ts` holds each list's rows (`view(list)`, `counts()`),
  the topics that group them (`topics()`, `groups(list, topic)`)
  and decides what a row's action does for its kind: a composer prompt
  accepts, then opens the composer; a background prompt only accepts, which
  starts its run; an entity suggestion accepts, then opens its item
  or draft; a routine suggestion saves its drafted routine. Whether a row is
  then done is the server's: a reply suggestion stays open until the person
  replies on its thread (the browser fixture's Send replies plays that).
  `look` opens what a prompt or routine would do without accepting it, and
  `open` what a finished one left.
- `suggestion-actions.ts` is the only place that knows the app's splits, composer
  and routine suggestions.
- `draft-origin.tsx` is the footer the email thread draws under a reply
  draft a session wrote (`rendering.renderDraftOrigin`, supplied in
  `features/email-thread/email-thread.tsx`). `draftOrigin` in
  `core/suggestion.ts` finds the feed's suggestion, open or done, whose draft
  is that message; `queries/draft-origin.ts` reads the feed's own entry and
  never polls. Its **Drafted by Macro** opens For you with that suggestion
  shown first, on Done once it is done (`openSuggestion`, the
  `forYou.suggestion` search). When another split already shows For you
  (`paneShowing`, leaving out the split the open starts in, as next-soup
  does), it opens from the thread's split without `preferNewSplit`,
  so the router's claim yields to that split, and `focusShownPane` gives it the
  keyboard, as search results do (`docs/agent-guide/search.md`); asking for a
  new split would update For you without bringing it up. On touch, stacked
  panes keep opening For you as before. The split focus browser test checks
  it with and without room for another column. The bar
  links the suggestion's other `about` items, and
  Rewrite opens the agent composer with the thread mentioned and the request
  typed, unsent, and first calls the thread's `onRewrite`, so the reply reads
  its draft again when the session sent from that composer finishes a turn.
  A send time takes the card's footer instead, and a draft whose suggestion
  has left the feed (done over a day ago) has none.
- The first generation starts in onboarding, not here: connecting an inbox
  calls `/suggestions/generate` once when either the person's suggestions or
  routine suggestions are on (`features/onboarding`,
  `useSuggestionGenerationEnabled`).

## Start here

- `core/suggestion.ts`: the suggestion and feed model.
- `primitives/feed.ts`: the lists, row actions, dismiss and undo.
- `core/lists.ts`: which list holds a suggestion, and a row's states.
- `core/topics.ts`: which sections group Today's rows, and their sidebar colours.
- `route-views.tsx`: the production composition.

## Scope

- Owns: the For you route and its sidebar entry.
- Not here: routine suggestion wording and saving →
  `features/routine-suggestions` (`useForYouRoutineSuggestions`); recording that
  the person opened the app → the app shell.

## Checks

- `bun --bun ../../node_modules/vitest/vitest.mjs run src/features/suggestions` from `apps/web`.
- `bunx playwright test --config src/features/suggestions/browser-test/playwright.config.ts`
  from `apps/web`: For you over a scripted source, dark and light.

## Gotchas

- Clicking Run on a background suggestion is the approval, and there is no
  approval UI: a run that posts or sends something leads its line with
  `sends`, so it is read before Run and is never the part a long line cuts
  off; it stays there while the run is under way and after it failed, since
  Retry sends it again. A run that sends nothing doesn't say so.
- The server decides and the page shows: each suggestion's `status`, the
  feed's order (what waits or runs, then what is done), `isNew`, what a
  finished one left (`result`, absent until its run
  settled), a reply's `waitingSince`, `from` and draft `preview`, and a
  routine suggestion's `routine` sentence and when-line. Don't
  derive any of these here.
- A dismissal is sent at once and its row shows dismissed from the press
  (the feed drops the suggestion before the call answers); it stays as a row
  for the visit, and Undo calls `POST /suggestions/{id}/restore`, which the
  server allows for a few minutes. `restore` takes the suggestion as the row
  held it, so it shows open at once, back in the feed, even if the read after
  it fails or lands behind a read that predates the restore, unless the
  suggestion was written to again meanwhile; it resolves once the feed's
  readers have the restored row, without waiting for the read after it.
  Don't cancel the feed's reads there: another write waiting on its read
  would be let go on a feed from before it. Each write also waits for
  the reads later writes started while its own was out, and the ones that
  replaced those (`followReplacingReads`), since a later write's read
  replaces its own; a poll, or a read started after its own answered,
  doesn't hold it. A dismissed routine suggestion has no Undo: its idea goes
  with it, which the server can't bring back. A dismissal also reads the
  routine ideas again, for the sidebar's Ideas count, dropping a read already
  out (it may predate the dismissal); the row doesn't wait for it. A failed
  dismissal reads the feed again to learn what happened: still listed and
  waiting, it was refused and the row opens with the failed-action line; no
  longer listed, the server has it (only the answer was lost), so the row
  stays dismissed, with Undo; settled first (a run finished), the row shows
  what it left. The Ideas count is read again either way; a refused Undo says
  it may be too late. The Undo that replaces a pressed Mark done or Dismiss takes the focus
  it left, once it can be pressed, unless the person pressed or focused
  something outside the row meanwhile (`createFocusHandoff`). A menu or
  dialog action runs only once its menu or dialog has closed and handed focus
  back (`onCloseAutoFocus`), so closing doesn't take the focus back from Undo. Dismissing a
  running suggestion stops its run (the control and the row say so), and
  restoring it brings it back open, not running.
- Leaving For you calls `POST /suggestions/viewed` (also on `pagehide`, with
  `keepalive`): what is proposed after that is new next time.
- Accept sends the suggestion's `updatedAt` as the row read it. If the suggestion was
  rewritten since, the server refuses (409) and answers with the suggestion as it
  is now: the source puts that in the feed and answers `changed`, and the
  row shows the new text with a note, so nothing is taken up or run on text
  the person didn't see.
- The page is a sidebar of lists and the chosen list (`?view=`, Today by
  default) under its name and the date (`views/for-you-view.tsx`,
  `components/for-you-sidebar.tsx`). Every change of list, from the sidebar
  or from history, and choosing the list already shown, opens the list at its top, unless a link names a
  suggestion to scroll to. Its row also takes the keyboard (`data-suggestion-press`), as a list opened
  on an item focuses it, once For you's split is active and the row is shown, unless the person put
  focus inside the split meanwhile; the split itself holding it doesn't count. `core/lists.ts` says which suggestions
  each list holds: Today all that wait or run, To do entity suggestions,
  Suggestions prompts and routines, Done what the server lists as done. Each
  list's count is the server's (`counts`), so a row that settles here stops
  being counted while it stays in view. The sidebar's Routines links
  (`queries/routines-source.ts`: idea and routine counts, a routine's
  switch) open Agents → Routines; `features/routines` and
  `features/routine-suggestions` own those screens, so only import from them.
- What waits or runs, and what settles or is dismissed during the visit,
  stays where it was until the person leaves (`core/hold.ts`); its row
  shows the settled state (`RowState`): marked done (struck through, with
  Undo while the page can restore it), a finished run (a green check and
  the one line its run reported, `run.report`, else its summary), a routine
  turned on (a green dot and when it runs, Edit and the routine's switch),
  or dismissed (Undo). Switched off from its row, a turned-on routine reads
  "is off" with a grey dot. With nothing waiting in Today, the page says "You’re
  all caught up" above whatever settled here.
- Sections are the server's topics (`suggestion.topic`, `feed.topics` with
  each one's name): areas of the person's work a generation sorts its
  suggestions into. The page decides only which to show: every area
  (`area:*`; earlier generations' sender and event topics group nothing until
  the feed is generated again) with a row, one row or more (an area keeps its place night to night, so a lone row
  still goes under its heading), in Today alone, in the order of its first
  row; a row that settled during the visit still counts, so a section doesn't
  come apart while the person works through it. Rows in no shown section come
  first, with no heading, then each section under its name; with no section
  Today is one flat list. A topic's `reason`, which earlier generations wrote,
  isn't shown. The sidebar lists the same sections with how many of their rows
  wait; choosing one (`forYou.topic` in the URL, which replaces
  `forYou.view`) shows its rows alone, its name as the page's, over the date.
  One that groups nothing shows Today for as long as that holds: the URL keeps
  it, since a cached feed may lack a new topic.
- A section's hue colours its square in the sidebar (`huesOf`, taken in key
  order, so reordered rows keep theirs); rows' tiles take the suggestion's own
  colour, below.
- Every row is one `components/suggestion-row.tsx`: an `Item size="sm"`
  with `border-0`, 56px whatever its state (`h-14`), a 32px tile, a
  `text-ink` semibold `text-sm` title and one much lighter 13px line
  (`text-ink-disabled`, the lightest ink that still reads at 4.5:1 on the
  page in both themes; the age uses it too): the title stands out, the line
  stays out of the way. The row's hover and focus fill darkens the page below
  4.5:1 for it, so the line rises to `text-ink-subtle` while the row is
  pointed at or focused, as do a done row's time and a dismissed row's
  title. A line in a tone of its own (`RowLine`'s `tone`: a failure, a
  note) keeps it. Both stay on one line, cut where the row ends; pointing at a cut line
  shows all of it (`Cut`). A failed action or a rewritten suggestion replaces
  the line with its note, after what the run sends (`SendsFirst`). The rows
  sit flat on the page: no cards, outlines, or local surfaces.
  `for-you.browser.e2e.ts` holds that every row in a list is the same height.
- A tile shows the icon and colour the generation picked for the suggestion
  (`suggestion.appearance`, the routines' `EntityAppearance` set, drawn with
  `AppearanceGlyph` over `bg-current/15` as routine tiles are), else its
  kind's glyph and tint (`suggestionLook`). A settled row's tile is neutral or
  shows how it stands.
- A row that waits or runs has no action button. Pressing it (anywhere but
  its own controls) opens `components/suggestion-dialog.tsx`: the app's
  `Dialog` with the tile, title and summary, then what taking it up makes as
  one nested card: headed by what a run sends (since Run is the approval),
  who a reply goes to (its thread beside it), "Opens a chat with" or when a
  routine runs, over the run's or chat's prompt, the routine's sentence or the
  reply's draft (scrolling inside the card in `Scroll` when long; a draft
  with no text shows only the header), with how a run stands in its footer.
  Then the items it is about (each opens it, `feed.openAbout`; the draft's
  thread is left out, a cited message in it is not) and its actions: the destructive one (Dismiss, or Stop
  the run and dismiss) as a `ghost` button on the left, the rest in a "…"
  menu, and a `primary` button for the main one. Every action closes the
  dialog first. Opening it takes nothing up. A done row, and a just-finished
  run's, opens the same dialog, with what it left done in the card's footer
  (a run's report, else the summary) and Open (`feed.open`) as its one action.
  The dialog has no Kobalte trigger, so on close (`onCloseAutoFocus`) the
  row's title takes focus, however the row was pressed, before the action
  runs, unless focus has already moved out of that dialog. Accept and Mark
  done take the suggestion the dialog or menu showed when the action was
  pressed (`onAccept(suggestion)`, `onMarkDone(suggestion)`), not the row's
  entry after the dialog closed: a feed read in between can bring a newer
  `updatedAt`, which would pass the server's version check for text the
  person never saw.
- At rest a waiting row shows only its age, right-aligned (`RowEnd`).
  Pointing at it or focusing in it shows its "…" menu
  (`components/suggestion-menu.tsx`, `data-suggestion-hover`), which holds
  the dialog's actions but its main one, so taking a suggestion up always
  goes through the dialog and what its run sends: a look where there is one
  (Edit in chat, Open session, Review routine), then Mark done where taking it
  up finishes it (`doneWhenTakenUp`; never a reply, whose person's reply
  finishes it, or a run, which taking up starts) and Dismiss (Stop the run and
  dismiss while it runs). Its items are kept by place (`Index`), so a feed
  read that rebuilds the actions keeps the focused one. The age and the menu
  share one cell, which keeps
  room for the wider of them while either is hidden, so nothing in the row
  moves and a cut title never runs under the age; the menu stays shown while
  it is open.
- The main action, by kind: Run, Open chat, Turn on or Retry for work Macro
  can do; Open or Open draft for a to-do; Stop while a run is under way
  (`feed.stop`; the run's `stopping` flag reads "Stopping…" until the
  server opens it again). A settled row keeps its own controls (Undo, Edit
  and the routine's switch, Open on a finished run); pressing a marked-done
  or turned-on row opens what it left (`feed.open`), and a done or finished
  row opens its dialog. Rows don't open in place.
- Marking done and turning a routine on each show a toast: Undo for the
  first, View routine (the saved routine, `savedRoutineId`) for the second.
- Nothing on a row is loud: its controls are `secondary` or `ghost` buttons
  (no `primary`; the dialog's main action is the one `primary`), and colour is
  left to the row's tile, the settled marks and a failed run.
- The API has no due times; a to-do's "2 days" is the feed's `waitingSince`,
  or when the suggestion arrived without it (`ageLabel`).
- Rows are kept by suggestion id (`Key`), so a feed read updates a row in
  place: don't key a branch on an object that is rebuilt on every read. A
  row keeps its place when its status changes.
- What a row holds belongs to the account that read it. Accept and
  regenerate compare the signed-in account before acting on an answer.
- Gate every entry point with `useSuggestionsFlag`, which is also false on touch.
