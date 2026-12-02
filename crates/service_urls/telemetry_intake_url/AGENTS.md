# telemetry_intake_url

## What it is

`TelemetryIntakeUrl`, the OTLP/HTTP intake for clients outside the service
network. Defaults and override behavior match the telemetry intake contract.

## Boundaries

- Depends on: `service_url`.
- Used by: agent service compositions and the `macro_service_urls` facade.

## Checks

- `cargo test -p macro_service_urls` covers parsing, defaults and overrides.

## Related

- Group: `../AGENTS.md` · Rule: `.agents/rules/config-and-service-urls.md`.
