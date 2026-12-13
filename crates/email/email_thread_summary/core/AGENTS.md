# email_thread_summary_core

The `ThreadSummaryReader` port. No I/O. Family guide: [`email_thread_summary`](../AGENTS.md).

## Map

- `ThreadSummaryReader` (`lib.rs`): reads thread summaries by inbox and thread ids.
- `ThreadSummaryError` (`lib.rs`): the port's one error, so trait-object holders
  such as search never name the store's error type.
