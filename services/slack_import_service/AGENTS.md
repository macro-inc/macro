# slack_import_worker

Imports Slack archive exports into Macro channels as a durable, resumable
process, and reconciles cross-message references afterwards. It sends no
emails or notifications. Export parsing and the job ledger live in
`crates/importers/import`; Slack types in `crates/comms/slack_integration`.

## Gotchas

- `src/composition.rs` is the one place allowed to coordinate the `import` and
  `slack_integration` crates in a transaction; never add that coordination to
  either crate's own adapter.
- Channel creation, roster and activity transactions record Soup updates for
  committed changes; completion queues the final update and marks the progress
  receipt.
- `tests/archive_import/process_recovery.rs` kills the process mid-import, and
  `kill_boundaries.sql` encodes the exact points it resumes from: a new write
  step likely needs a new boundary there.
- Take channel message-write admission before the historical write transaction and hold it through checkpoint commit. Reference repair rechecks its unfenced candidate under the write fence, skipping changed, locked or ineligible jobs with a keyset cursor that resets only at the end of the keyspace.
