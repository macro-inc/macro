# agent_egress_core

The domain: models, ports and services. No I/O. Family guide: [`agent_egress`](../AGENTS.md).

## Map

- `approval`: Holding an MCP tool call until the session's owner approves it.
- `error`: Failures a proxied call can end in.
- `model`: Vocabulary: grants, slugs, targets, and the transport-neutral request and response the service passes through.
- `observed_body`: A response body that logs how long it lived and how it ended.
- `ports`: The capabilities the service needs from the outside.
- `service`: The service itself.
