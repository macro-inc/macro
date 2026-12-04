# agent_inmem_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_inmem`](../AGENTS.md).

## Map

- `ask_user`: Model-callable adapter for ACP elicitation.
- `rig_engine`: Composition root for the production turn engine: the shared rig agent loop over the Macro product toolset.
