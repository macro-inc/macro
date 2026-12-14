# email_labels_core

Label rules over statement-sized ports: Gmail pending-write turns, label writes
and catalog upserts. Family guide: [`email_labels`](../AGENTS.md).

## Map

- `state`: pending-write folding and restoration, batch validation, catalog
  policy, and the ports they run over.
- `statements`: `LabelStatements`, the reads and writes on a caller's
  transaction (thread lock, thread gains, Gmail label replacement).
- `reads`: `LabelReads`, label reads on their own connection.
- `resync`: which of Gmail's labels a stored message keeps.

## Boundaries

- No SQL; `email_labels_outbound` implements the ports.

## Checks

- `just rust-test -p email_labels_core`.
