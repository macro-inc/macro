# integrations_outbound

The outbound plumbing the sources share, for the source crates and `integration_catalog` only: consumers depend on `integrations_core` (layer `integration_plumbing`, CS-75). Modules are `#[doc(hidden)]`; never `pub use` one. Sources: `../../sources`; composition: `../../integration_catalog`. Family guide: [`integrations`](../AGENTS.md).

## Map

- `app_metadata`: `ShippedMetadata`: display metadata Macro ships (`native_apps.json`: every `mcp_overlays` vendor server, GitHub, and the apps a hosted source aliases that no snapshot has, such as Composio's Meta Ads; `pipedream_apps.json`: the Pipedream directory snapshot). Move or edit entries, never derive serving from them.
- `audit`: `TracingAuditSink`: one `connectors::audit` event per call.
- `redirects`: A vendor redirect on a proxied API call (a pre-signed URL): no Authorization or DPoP, at most 5 hops, https only, through `guarded_http`.
- `guarded_http`: SSRF-guarded HTTP for MCP servers (`McpHttp`), over `public_address::guarded`.
- `hosted_apps`: Nango's and Composio's app ids and list cache.
- `mcp_servers`: The `mcp_servers` rows, Macro's OAuth client for them (`OAuthClient::pending_sign_in` peeks a flow's user and server without consuming it), and `server_rows::ServerRows`, the row logic `source_native` and `source_custom` share.
- `overlays`: `Overlays`/`OverlayCatalog`: the built-in vendor MCP servers (`mcp_overlays`). `Overlays::is_built_in` splits `mcp_servers` rows between `source_native` (built in) and `source_custom` (added by URL); both must use it.
