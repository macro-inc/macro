# ai_usage_core

The domain: models, ports and services. No I/O. Family guide: [`ai_usage`](../AGENTS.md).

## Map

- `call_diagnostics`: A provider attempt's served tier and prompt cache miss reasons, stored with its observation.
- `counting`: Shared policy for user quota admission and prospective usage counting.
- `financial`: Financial invocation contracts, independent of mutable analytics pricing.
- `financial_service`: Durable financial lifecycle.
- `ports`: Cost model types and the ports the crate is built around.
- `service`: The cost service: resolves pricing, records usage, and answers queries.
- `tracking`: Observational evidence, deliberately incapable of authorizing or settling usage.
