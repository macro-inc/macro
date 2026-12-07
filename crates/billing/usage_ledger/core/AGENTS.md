# usage_ledger_core

The domain: models and ports. No I/O. Family guide: [`usage_ledger`](../AGENTS.md).

## Map

- `models`: `Sku` (kind = its name before the first dot), `Pool`, `EntityType`,
  `IdempotencyKey`, `NewUsage`, `RecordedUsage`, `billable`.
- `ports`: `UsageLedger::record`, for producers.
