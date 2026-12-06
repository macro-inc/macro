---
vendor: autodesk
apps: [autodesk, autodesk_fusion]
state: needs-human
portal: https://aps.autodesk.com/myapps (APS apps); Fusion MCP allowlist by request to Autodesk
account: connect@macro.com (APS Free plan; developer hub "Macro Connect"; Fusion hub "Connect Test" on a 30-day trial)
submitted:
last_contact:
next_action: "Human: clear Autodesk's hCaptcha once on a dev consent as connect@ (it shows on every sign-in route in Connect's browser); then agent: read on dev, check a refresh, merge branch tod/autodesk-live (live + live-check read). Autodesk: admit the CIMD ids to the Fusion MCP (mail 1a23c0504b049c56)"
next_action_owner: human
due: 2026-12-12
---

Two catalog entries, one vendor: `autodesk` is Connect's API connector over
Autodesk Platform Services (APS) on Connect's own APS app; `autodesk_fusion` is
Autodesk's own Fusion Data MCP, reached with Connect's CIMD client. They sign
in at different authorization servers, so each is its own grant
([decision](../docs/decisions.md)).

## Requirements

### `autodesk`: Connect's own APS app (`own_app`)

- [x] **Autodesk account** for `connect@macro.com` (2026-12-03). Signup stopped at an
  hCaptcha on 2026-12-02: a human step.
- [x] **APS app** (2026-12-03) at <https://aps.autodesk.com/myapps>: a Traditional Web App
  (confidential client), with the Data Management API, and both callbacks,
  `https://connect.dev.macro.com/v1/oauth/callback` and
  `https://connect.macro.com/v1/oauth/callback`.
- [x] **Credentials** (dev and prod, 2026-12-05) in encrypted Connect Pulumi `ownAppCredentials` as
  `autodesk` (`clientId`, `clientSecret`), dev first, then prod. Not needed
  while the app is pending and off `previewApps`: `infra/stacks/macro-connect/index.ts` asks only
  for live or previewed own apps.
- [ ] **Conformance**: put `autodesk` on dev's `previewApps`, consent as
  connect@, call `list_hubs` and `get_download_url` through the gateway, see a
  token refresh. Then record observations and a vendor profile
  (`connect/tooling/calibrate.sh autodesk`), add the live check's read, and go live.
- [ ] **Account-level provisioning**: Autodesk Construction Cloud and BIM 360
  accounts only show an app's data once their admin adds it as a custom
  integration; Fusion and personal hubs need nothing. Check on the first
  consent which hubs `list_hubs` returns.

APS's OAuth (APS's OAuth v2 docs): authorize
`https://developer.api.autodesk.com/authentication/v2/authorize`, token
`.../authentication/v2/token` (HTTP Basic or `client_secret_post`; Connect
sends the secret in the form), revoke `.../authentication/v2/revoke` (RFC
7009). Access tokens last 60 minutes; refresh tokens 15 days, single-use, a
new one on every refresh. Connect refreshes one grant at a time under a row
lock, saving the rotated token even if the caller hangs up.

### `autodesk_fusion`: Fusion's MCP allowlist (`cimd`)

- [ ] **Autodesk admits Connect's CIMD client ids**
  `https://connect.dev.macro.com/v1/oauth/client-metadata.json` and
  `https://connect.macro.com/v1/oauth/client-metadata.json` to the Fusion MCP's
  API product. The channel isn't known yet: find it (APS support or the
  Fusion MCP docs) and ask from connect@ once the account exists, quoting the
  AUTH-001 answer below.
- [ ] **Conformance** as above: consent on dev, a read, a refresh.

Probe, 2026-12-02:

- `GET`/`POST https://developer.api.autodesk.com/fusion/mcp` unauthenticated:
  401, `WWW-Authenticate` `resource_metadata=https://developer.api.autodesk.com/.well-known/oauth-protected-resource/fusion/mcp`.
- That metadata: 200, `resource` the MCP URL, `authorization_servers`
  `[https://developer.api.autodesk.com/mcpauth]`, `scopes_supported`
  `[mcp:read, mcp:write]`.
- `https://developer.api.autodesk.com/.well-known/oauth-authorization-server/mcpauth`:
  200, issuer `https://developer.api.autodesk.com/mcpauth`, authorize and
  token at `/mcpauth/v1/authorize` and `/mcpauth/v1/token`, revocation at
  `/mcpauth/v1/revoke`, PKCE `S256`, token auth `none`,
  `client_secret_basic`, `client_secret_post`,
  `client_id_metadata_document_supported: true`, no `registration_endpoint`;
  scopes include `mcp:read`, `mcp:write`, `offline_access`, `openid`, `email`.
- `/mcpauth/v1/authorize` with either of Connect's CIMD client ids: 403
  AUTH-001 "The client_id specified does not have access to the api
  product". With Claude's CIMD URL: 302 to Autodesk's login. So the server
  takes CIMD, from an allowlist.

## Scopes

- `autodesk`: `data:read`. Hubs, projects, folders, items and versions
  (Data Management), and signed downloads of stored files (OSS), read only.
- `autodesk_fusion`: `mcp:read` for Fusion's read tools, `offline_access` for
  a refresh token. `mcp:write` is not asked for.

## Log

- 2026-12-02: Eric named Autodesk on a call: "an API and an MCP on the
  connect side". Probed the Fusion MCP (above): CIMD, allowlisted, Connect's
  client ids refused with AUTH-001. Started an Autodesk account for
  connect@macro.com; signup stopped at an hCaptcha. Both entries added as
  `pending`.
- 2026-12-03: Real end to end, local Connect built from tod/autodesk with the
  real APS app (localhost:18080 callback added to it): real consent as
  connect@, then list_hubs, list_projects, list_folder_contents, get_item,
  get_download_url and download_file all answered from Autodesk; a real .f3d
  (232 KiB) and an .stl came back byte for byte. Macro's local stack from
  tod/fusion-import then imported both through that Connect, bytes intact,
  and a re-plan copied nothing. Differences from the mock: a new account has
  no data hub (Fusion's web app makes one, which starts a 30-day trial); a
  Fusion Team project's one top folder is its root and carries the project's
  name, so Macro mirrors hub/project/root as three folders of one name;
  files uploaded on the web keep their extension in the item name. Not run:
  token refresh against Autodesk, revocation, nested folders, pagination.

- 2026-12-05: Connect PR 373 merged (ee5b8fb) and deployed. The APS app's
  client id and secret are in encrypted Pulumi `ownAppCredentials.autodesk` on
  dev and prod (prod's preview: no change while the app is pending), and
  `autodesk` is on dev's `previewApps`. The dev consent as connect@ stopped at
  Autodesk's sign-in: an hCaptcha image puzzle on the email route and on
  Continue with Google, before any password. Branch `tod/autodesk-live` holds
  the live flip, `list_hubs` as the live check's read and an APS hubs read;
  it merges after a consent and a read on dev, and a refresh seen.
