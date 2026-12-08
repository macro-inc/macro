# agent_runtime_protocol_core

The domain: models, ports and services. No I/O. Family guide: [`agent_runtime_protocol`](../AGENTS.md).

## Map

- `action`: Caller-facing agent actions and their ACP translation.
- `channel`: A typed duplex channel over the logical protocol stream.
- `connection`: Role-oriented connections over a logical Agent Runtime Protocol stream.
- `context`: The log frame an agent leaves when it summarizes its own context.
- `credential`: The Macro credential an external runtime's running agent holds.
- `ports`: The physical transport port.
- `review`: The log frame a saved review leaves each time it changes.
- `schema`: Versioned protocol message types.
- `tool_approval`: The log frame an MCP tool call held for the owner's approval leaves.
- `turn`: Agent-neutral reconstructed turn lifecycle.
- `notification`: Typed durable system events.
