# What doesn't fit the definition format

Macro Connect's 56 live apps (macro-inc/macro-connect `30d466b`) as
definitions in `connector_core::provider_def`: where the format, or the
service behind it, can't say what Connect did, and what each definition
does instead. Decisions marked *(manager)* came from `connector-build`.

## The format

| Definitions | What doesn't fit | What they do instead |
|---|---|---|
| every Google provider | `alias` inherits whole sections, so an alias can't change scopes or `resource`; every Connect Google app asks for its own scopes, and the MCP ones send their own `resource`. | No aliases. Each Google provider has its own `connect`, and its provider secrets hold the same Google client under its own ID: `google-mail-mcp` and `google-calendar-mcp` the "Macro Connect agent" client (project macro-435922; the old macro-connect client retired in both stacks); `google-docs-mcp`, `google-sheet-mcp` and `google-drive` the verified "Macro Connect Drive" client on prod (old macro-connect client retired for docs and sheets on prod) and the macro-connect client on dev; every other Google provider the macro-connect client. |
| `datadog-*-mcp` (7) | Connect's `datadog` is one app with seven sites. Its MCP hosts (`mcp.datadoghq.com`, `mcp.us5.datadoghq.com`, `mcp.datadoghq.eu`, …) don't fit one `{site}` placeholder: a placeholder fills one DNS label and a host must end in two literal labels. | One provider per site, each its own MCP and authorization server, as Datadog runs them. A Connect row's tenant picks the provider (`connect_apps.yaml`); rows without one are US1, and `datadog_us5` is `datadog-us5-mcp`. |
| `zendesk-mcp` | Connect required each Zendesk account's own OAuth client (`byo = "required"`, its `tenant_clients` table): Zendesk hasn't approved Connect's CIMD client. Nothing holds a per-connection client, and the Macro-only service has none. `McpOauth` asks nothing first, but the server is per account. | A deliberate difference from Connect *(manager)*: the service's CIMD client (the host's `/v1/oauth/client-metadata.json`), and the goldens pin it, not Connect's `{client_id}`. `zendesk-mcp` connects only once Zendesk accepts CIMD. Connect hook `zendesk_subdomain` (connector-mcp) asks the subdomain and saves `subdomain`. |
| `granola`, `granola-mcp` | Connect asked for a Granola API key inside the MCP connect and stored it beside the grant. | Two providers: `granola-mcp` (CIMD, `params: {prompt: login}`) and `granola`, a key form. The migration moves the key to a `granola` connection (`api_key_provider`). |
| `granola` | Granola's API has no "who am I" (docs.granola.ai/api-reference). | Identify reads the newest note's owner (`GET /v1/notes`, `/notes/0/owner/email`). It fails for a key that can read no summarized note, and can name a teammate for a workspace-wide key. Needs an identify hook, or a Granola endpoint, to be right. |
| `slack` | `scope_param = "user_scope"`, `scope_separator = ","`, the bot `scope=team:read`, `token_response = "slack_v2"`, `legacy_scopes`. | `scopes: [team:read]` (sent as `scope`) and `params.user_scope` = the user scopes comma-joined, byte for byte what Connect sends; `token_path: authed_user.access_token`, `token_config.team_id`. The bot token (App Home) isn't kept: App Home is dropped. `legacy_scopes` needs no field: nothing in the service compares a grant's scopes with the definition's, so grants holding `search:read` keep working. |
| `linear` | Scopes comma-joined on the authorize URL; GraphQL only, so identify needs a body. | Hooks `connect: comma_scopes`, `identify: linear_viewer` (connector-catalog). |
| `notion` | Token requests as JSON with Basic client auth (`json_basic`); revoke as JSON with Basic. | Hooks `token_request: json_basic_token`, `revoker: json_basic_revoke`. |
| `jira` | Token requests as JSON with the secret in the body (`json_post`). Jira's REST base path holds the site's `cloud_id`, which a base URL may only take from config saved while connecting. | Hook `token_request: json_post_token`. `base_url: https://api.atlassian.com`; identify (accessible resources) saves `cloud_id`, and callers send `/ex/jira/{cloud_id}/rest/...` paths, as Macro's Jira importer does. The account is the first site (no `read:me` scope). |
| `github-mcp` | GitHub's revoke URL holds `{client_id}`, which isn't a config value, so it can't be a `revoke_url` template. | No `revoke_url`; hook `revoker: github_revoke` owns the URL. |
| `dropbox-mcp`, `linear` | Bearer-header revoke (`revocation = "bearer"`). | Hook `revoker: bearer_revoke`. |
| `granola-mcp` | Connect revoked at `https://mcp-auth.granola.ai/oauth2/revoke`, which Granola's authorization server metadata doesn't list; `McpOauth` has no revoke URL. | None: whether the MCP connect revokes there is connector-mcp's (it reads the metadata's `revocation_endpoint`). Every other CIMD/DCR app's registry revoke URL equals its metadata's. |
| `airtable-mcp` | Registry says DCR, but Airtable's authorization server also takes CIMD, which the MCP connect would prefer; `McpOauth` has no registration preference. | Hook `connect: mcp_dcr` (connector-mcp) forces DCR *(manager)*, matching Connect's registry, its goldens, and the migrated grants' DCR registrations. |

## The service (not the format)

- **Whole-grant revokes** *(manager)*: a revoke at Google (every client of
  the project), Slack (`auth.revoke` ends the user's token for every
  install), Meta (`/me/permissions`) and Pipedrive ends the vendor user's
  whole grant. Connect skipped it when dev shares the vendor app with prod
  and when another live connection rides the grant; a revoker can't see
  either. Every Google provider, `slack`, `meta-mcp` and `pipedrive-mcp`
  use `revoker: revoke_never` and carry no `revoke_url`: disconnecting
  leaves the grant at the vendor.
- **MCP grants that can't be revoked** *(manager)*: `jira-mcp`,
  `confluence-mcp`, `trello-mcp` (Atlassian) and `todoist-mcp` use
  `revoker: revoke_never`, so disconnect reports `not_revocable` and the
  grant stays alive at the vendor. Atlassian's `/oauth/revoke` answered
  the RFC 7009 revoke for a CIMD grant (form: `token`,
  `token_type_hint=refresh_token`, `client_id` = the metadata-document URL)
  with 401 `access_denied` on every real token, though the same request
  with an unknown token answers 200. Unexplored lead: its metadata lists a
  `urn:ietf:params:oauth:grant-type:token-revoke` grant type. Todoist's
  `/api/v1/revoke` refuses any revoke without a client secret (401,
  `error_code` 477), and the CIMD client is public; only a confidential
  DCR client could revoke, which would change the client Connect used.
- **Per-customer clients** *(manager)*: new consents use the shared CIMD
  document and callback. Migrated grants that need more, by provider:
  - `cloudflare-mcp`, `klaviyo-mcp` (CIMD): the grant's client ID is
    `https://<host>/v1/oauth/clients/{partition}/client-metadata.json`,
    `<host>` the one the consent ran on (prod `connect.macro.com`; dev
    `connect.dev.macro.com` or `connect-dev.macro.com`). The authorization
    server may fetch it again, so the service must answer
    `GET /v1/oauth/clients/{partition}/client-metadata.json` on that host
    with Connect's document: `client_id` = that URL, `redirect_uris` = the
    host's shared `/v1/oauth/callback`, the rest as the shared document
    (services/connect_api/src/main.rs `partition_client_metadata`). The
    core serves it for each partition in `ServiceConfig.cimd_partitions`
    (Macro's, set at deploy). Refresh sends that URL as `client_id`, so it
    goes in the connection's config.
    `{partition}` is 32 lowercase hex digits, the first 16 bytes of
    SHA-256(`connect-oauth-client:<customer id>`) (domain/oauth.rs
    `client_partition`); for Macro's grants, Macro's customer ID.
  - `paypal-mcp`, `webflow-mcp` (DCR): the registration holds
    `https://<host>/v1/oauth/callback/{partition}` as its only redirect
    URI. Refresh doesn't send a redirect URI, so migrated grants need only
    the registration itself (client ID and secret, by issuer) in the
    `ClientRegistry`; the callback path is needed only to authorize again on
    that registration, which new consents don't do.
- **MCP scopes and `resource`** *(manager)*: solved. Catalog MCP servers
  send exactly Connect's scopes (the definition's, else `offline_access`
  alone when the authorization server lists it) and `resource` (the server
  URL as url::Url writes it), so `authorize_urls_equal_connects_on_every_host`
  matches Connect byte for byte on every host.
- **Own-client MCP servers** (`oauth2_code` + `api.mcp_endpoint`, Nango's
  shape for `hubspot-mcp`, `meta-mcp`): `google-*-mcp` (10), `github-mcp`,
  `hubspot-mcp`, `dropbox-mcp`, `pipedrive-mcp`, `meta-mcp`. Each sends
  Connect's `resource` in `params` and PKCE, as rmcp did; the catalog adds
  no `resource` of its own. The catalog uses MCP's identify for any provider
  with an `mcp_endpoint` (see "MCP accounts").
- **MCP accounts**: MCP has no standard "who am I". Identify takes the
  account from a definition's `identify.tool` (a tool called in the
  handshake's session), else the token response's `id_token`, else the
  authorization server's userinfo endpoint, else the server itself (one
  connection per user per server; a second account replaces the first on
  the same ConnectionId, and the label is the server's host). With tools:
  `github-mcp` (`get_me`), `notion-mcp` (`notion-get-self`), `todoist-mcp`
  (`user-info`), each checked against the live tool's answer. Userinfo
  listed (2026-12-07, may need an `openid` scope the grants lack, so
  opportunistic): `apify-mcp`, `attio-mcp`, `posthog-mcp`, `todoist-mcp`,
  `vercel-mcp`; no MCP authorization server we connect to was seen to
  send an `id_token`. Still the server, pending a live `tools/list`:
  `stripe-mcp` (`get_stripe_account_info`?), `jira-mcp`, `confluence-mcp`,
  `trello-mcp` (Atlassian's `atlassianUserInfo`?), `hubspot-mcp`,
  `sentry-mcp` (`whoami`?), and every other MCP definition; the Google
  MCP servers have no identity tool. Linear has no MCP definition (its MCP
  server is reached through the REST `linear` connection, whose identify
  names the viewer). Connections made before this keep the server as
  their account: reconnecting makes a new connection beside the old one.
- **REST hosts on own-client MCP grants**: those tokens were issued with
  `resource` = the MCP server. Google and GitHub tokens are not audience
  bound, so their REST hosts are allowed hosts. Dropbox
  (`api.dropboxapi.com`, `content.dropboxapi.com`), Pipedrive
  (`api.pipedrive.com`) and Meta (`graph.facebook.com`) are allowed on the
  vendors' documented behaviour for their ordinary OAuth tokens, not tested
  with an MCP-bound one. HubSpot's MCP auth app tokens: undocumented for
  `api.hubapi.com`, so none.
- **Keep-alive**: Netlify's refresh tokens die after 7 idle days
  (`refresh_token_expires_in`); Connect refreshed idle grants by that
  deadline. The core's sweep (`Housekeeping::refresh_due`) refreshes tokens
  whose access token nears expiry, which keeps the chain alive only while
  the sweep runs more often than the refresh token's idle limit; the
  definition has no field for a refresh-token deadline.
- **Google identify**: `GET /oauth2/v3/userinfo` gives `sub`; the grants
  hold `openid` but not `email` (adding it would change the consent Google
  verified), so the label is usually the account ID.

## Goldens

- Datadog's US3, EU1, UK1, AP1 and AP2 sites: Connect recorded no
  discovery for them, so no golden.
- `dialpad` (the other legacy callback app on dev) is pending: no
  definition, no golden.
