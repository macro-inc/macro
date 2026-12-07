# crates/connector

The connector service: connects users' third-party apps and calls them on
their behalf, so Macro never holds a credential for a user's app. It is
deployed on its own, on its own infrastructure, and shares Macro's Rust code.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`connector`](connector/AGENTS.md),
[`connector_defs`](connector_defs/AGENTS.md) (the provider definitions and
URL fixtures), [`connector_testkit`](connector_testkit/AGENTS.md) (test
doubles and the service suites; a dev-dependency only, never a normal one),
[`connector_token`](connector_token/AGENTS.md) (the connector token:
minting, verifying, local keys), and
[`connector_client`](connector_client/AGENTS.md) (the private API over
HTTP, for callers outside the service).
The binary is [`services/connector_service`](../../services/connector_service/AGENTS.md).
