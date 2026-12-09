# single_flight

Lets concurrent callers asking for the same thing share one piece of running work, per
process: overlapping permission lookups by one user run one database query
(`macro_db_client` item and call access, `entity_access::get_user_source_ids`). Keeping
results after the work ends is a cache the caller owns (the `cached` macro). The crate
docs in `src/lib.rs` state what happens on errors, cancellation and panics.

## Gotchas

- The key must name everything the output depends on: callers with equal keys receive
  the same output. A database lookup's key starts with a `DatabaseKey`.
- A caller that joins receives data as of when the run started. Never put a read that
  must see the caller's own preceding write behind it.
- `run` takes a function that makes the work, and the work must be `'static`: clone the
  pool and own the arguments inside it.
- `run` records `coalesced` on the caller's span when the span declares that field as
  `tracing::field::Empty`, and links a waiting caller's span to the span that started
  the work (`follows_from`), where the query's time is.
- `run` drops the work when its last caller goes away. `run_to_completion` instead
  spawns a task on the current Tokio runtime that drives the work to its end, so callers
  arriving before then join it; use it for work whose effects outlast the call
  (`get_user_accessible_items` keeps document checks).
- Only that task polls the work: callers wait for the output it delivers, because a
  caller polling alongside could meet the work poisoned by a panic on the task's thread.
  When the task ends without delivering (a panic, or the task dropped), it signals the
  panic and the waiting callers run the work themselves.
