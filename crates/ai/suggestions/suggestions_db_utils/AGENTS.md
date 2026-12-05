# suggestions_db_utils

Shared SQL for `suggestion`, `suggestion_routine`, `suggestion_target` and their
`suggestion_change` rows, written inside other crates' transactions: routine
suggestions (`crates/ai/routines/scheduled_action`) keep, dismiss, retire and save a drafted
suggestion with its `routine` suggestion, and the `suggestions` repository
shares the lock, limit and change-log helpers. Rules and limits stay in
`crates/ai/suggestions/suggestions` and are passed in. Tests need a live DB.

## Gotchas

- `add_routine_card` takes the person's advisory lock; call it before any other
  suggestion write in the same transaction, or limits can race.
- `move_routine_card` moves a card only from the state its routine suggestion's
  transition expects; only `crates/ai/routines/scheduled_action`'s
  `pg_suggestion_repo::transition` calls it, after locking the routine
  suggestion's row, and never takes the advisory lock.
