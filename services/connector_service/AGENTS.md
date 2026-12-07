# connector_service

The connector service binary: wires `connector_outbound`'s adapters and the
definitions in `connector_defs` to `connector_core`, serves `connector_inbound`'s
routers and runs the housekeeping scheduler (phase 1). Crates:
[`crates/connector`](../../crates/connector/AGENTS.md).
