# teammate_billing_core

The domain: models, ports and services. No I/O. Family guide: [`teammate_billing`](../AGENTS.md).

## Map

- `credits`: Teammates paused because their payer is out of AI credits, and woken when the payer can spend again.
- `models`: Wakes, and the rules they follow.
- `ports`: Ports of the teammate wake domain.
- `service`: The teammate wake service: stamping wakes and finishing them.
