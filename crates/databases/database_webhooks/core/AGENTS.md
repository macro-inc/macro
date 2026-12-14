# database_webhooks_core

The domain: models, ports and services. No I/O. Family guide: [`database_webhooks`](../AGENTS.md).

## Map

- `mapping`: A webhook payload as rows of a table: a JSON object per row, its keys naming columns, its values loosely typed…
- `models`: A webhook, and what creating and calling one answers.
- `ports`: What the webhooks service needs, and what it offers.
- `service`: The webhooks service: every decision beyond the receipt its caller minted, over its ports.
- `token`: Webhook tokens: `mdbw_<prefix>_<secret>`, kept only as a SHA-256.

## Scope

- Owns payload mapping, token operations, and live creator-access policy over ports.
- Compatibility `inbound` and `postgres` features activate no adapters here.

## Checks

- `just rust-test -p database_webhooks_core --all-features`
