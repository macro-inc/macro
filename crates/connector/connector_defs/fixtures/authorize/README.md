# Authorize URL goldens

The authorize URL Macro Connect sends today for each of its live OAuth apps,
on each public host, and the Client ID Metadata Document each host serves.
`tests/urls.rs` checks the service against them, through the definitions
and `connect_apps.yaml`.

Made by `generate.py` from macro-inc/macro-connect at `30d466b` (the
registry, and the vendor discovery Connect recorded in
`tests/vendor_observations/`, read from git; nothing at a vendor was
contacted), not from this crate's definitions, so the test compares two
independent sources. The script's docstring says which Connect code each
rule mirrors. Regenerate with:

    python3 -I generate.py ~/macro-connect 30d466b

Cross-checked once, 2026-12-06: every MCP-flow fixture (144: 48 apps × 3
hosts, Zendesk aside) equals what rmcp 3.10's `get_authorization_url`
returns for the same metadata, client, callback and scopes, plus the app's
`authorize_params`, after `state` and `code_challenge` are masked.

- `<host>/<app_id>.txt`: one URL and a newline. `<app>@api.txt` is the
  hidden `<app>:api` row's REST consent (notion, jira).
- Placeholders, written literally: `{state}`, `{code_challenge}`,
  `{client_id}` (own clients, whose IDs are encrypted Pulumi config; DCR
  clients, assigned at registration),
  `{partition}` (Connect's per-customer client: cloudflare and klaviyo CIMD
  documents, paypal and webflow DCR callbacks) and `{subdomain}`
  (Zendesk).
- `connect.dev.macro.com` is dev as deployed: slack (and dialpad, pending)
  send the legacy `connect-dev.macro.com` callback.
- `zendesk.txt` pins the service's CIMD client, not Connect's per-account
  client (`byo = "required"`): a deliberate difference, since the
  Macro-only service has no per-connection clients (GAPS.md).
- `datadog.txt` is the US1 site (rows without a tenant); `datadog_us5.txt`
  is US5. Connect recorded no metadata for its other sites.

`../discovery/<app_id>.json`: Connect's recorded discovery for each MCP-flow
app (protected-resource and authorization-server metadata, as
`tests/vendor_observations/<app>/metadata.json` at `30d466b` holds them;
contact fields dropped, Zendesk's account as `{subdomain}`). The URL test
serves them from the fake vendor so the service discovers the real
authorization endpoints.
