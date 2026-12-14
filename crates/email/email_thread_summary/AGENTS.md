# email_thread_summary

The summary an email thread shows in a list or a search hit: first and last
message times, when its owner last viewed it, subject, snippet and sender.
Readers outside the email service (search) hold the port as a trait object.
Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p email_thread_summary_core -p email_thread_summary_outbound`: the
  error text and the query's Postgres tests.
