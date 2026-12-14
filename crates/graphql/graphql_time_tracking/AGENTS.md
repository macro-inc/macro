# graphql_time_tracking

GraphQL adapter for Tasks time tracking, read and written by the web app through its
normalized cache: entries, the running timer, planned sessions, logged time and
`timeSummary`. The SDK and agents use the REST routes of `crates/projects/time_tracking`, which
owns rules and storage; exports stay on REST. Mounts on documents and `GraphqlUser` →
`crates/graphql/complete_graph`.

## Checks

- `just rust-test -p graphql_time_tracking`; `just rust-test -p complete_graph --lib time`.

## Gotchas

- Keep every required `SoupEntityEdges` method implemented in `src/test.rs`'s `TestEdges` adapter, returning empty facts for unrelated domains.

- Receipts are minted in `src/context.rs` as the REST router mints them: view to list,
  edit to log or start; `timeSummary` mints the project's view receipt.
- Error codes the web reads live in `graphql_error` (`src/lib.rs`); `TIMER_OVER_LIMIT`
  carries the timer in the `timer` extension.
- Replies carry every changed record with its id (the entry, the task with its Time
  logged and entries, the viewer's `GraphqlTimeTracking`) and load tasks through
  `PrimarySoupItemLoader`: a replica read would return the Time logged from before the
  write and the cache would keep it.
- `GraphqlTimeTracking.id` is the viewer's id, so a timer reply replaces `runningTimer`
  in the cache; never return another person's. `serverNow` is only meaningful on
  arrival: a cached copy is stale.
- `deleteTimeEntry` and `deletePlannedSession` answer success when the domain reports
  the record gone (`NotFound`), so a replayed delete settles instead of rolling back;
  every other refusal stays an error.
- `startTimer(input.plannedSessionId)` starts from one of the viewer's sessions, and
  `runningTimer.plannedSessionId` names it while it exists. `stopTimer.replacedSessionId`
  names the session a saved entry replaced, which is gone: drop it from the cache.
- `startTimer.stoppedReplacedSession` gives that session as it stood
  (`ReplacedPlannedSession`: `sessionId` and no `id`, so the cache never takes it for a
  live session); Undo sends it back as `input.restoreSession`. The deprecated
  `stoppedReplacedSessionId` goes after 2027-01-04.
- Sessions are private, so they hang off the viewer, never a task document: an edge on
  `SoupDocumentEdges` would read as anyone's sessions.
