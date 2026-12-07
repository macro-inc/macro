# connectors_core

The domain: models, ports, the connection rules, the services and the tool request/response types. No I/O: the live MCP session and toolset come in through the `McpRuntime` port. Family guide: [`connectors`](../AGENTS.md).

## Map

- `catalog`: App identity: the slug aliases (rule 4), the overlay lookup that decides when a native server is an app (rule…
- `discovery`: The catalog of connectable apps: browsing it, and what one app offers to a user who has not connected it yet.
- `models`: The public types of the connectors crate.
- `ports`: What the domain needs from each source, from the flag and from the overlay table.
- `resolve`: The rules: which connection counts for each app, and what it may be used for.
- `service`: The three services other crates use, and `Connectors`, the one implementation of all three.
- `service_events`: The connector service's events: what changed at the service, applied to Macro's index of a user's hosted connections.
- `sign_in`: Finishing a sign-in to a server by URL, when its authorization server redirects the browser back to Macro.
- `tokens`: The connector token: what Macro presents to the connector service to act for one user.
- `tools`: The connector tools' request and response types, which agents and Code Mode exchange.

## Checks

- `cargo test -p connectors_core`
