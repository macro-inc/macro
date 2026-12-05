# agent_harness_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_harness`](../AGENTS.md).

## Map

- `app_connections`: Continuing a session after its owner connects an app.
- `capability_discovery`: Authenticated ACP capability discovery.
- `conversations`: Authenticated agent conversation metadata and controls.
- `mode_choice`: Authenticated Auto mode choice for the agent composer.
- `model_load`: Authenticated model discovery.
- `repositories`: Authenticated repository and branch listing.
- `runtime_gateway`: The runtime gateway: where user-run harnesses dial in to serve their agents.
- `tool_approvals`: Answering tool calls held for the session owner's approval.
