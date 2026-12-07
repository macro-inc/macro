#!/usr/bin/env python3
"""Regenerates the authorize URL fixtures from Macro Connect itself.

Independent of this crate's definitions: it reads Macro Connect's registry
(`registry/apps/*/app.toml`) and its recorded vendor discovery
(`tests/vendor_observations/*/metadata.json`) at one commit of
macro-inc/macro-connect, straight from git (nothing is checked out or
changed), and builds each authorize URL the way Connect's code does at that
commit:

- own client, REST flow (an app's `[api]`, and the hidden `<app>:api` rows):
  `OAuthService::api_authorize`, services/connect_api/src/domain/oauth.rs.
  Order: response_type, client_id, redirect_uri, state, the app's
  `authorize_params` (sorted; the scope parameter's own name skipped when
  scopes are sent), then `scope_param` = scopes joined by `scope_separator`.
- MCP flow (CIMD, DCR, or an own client on an MCP server):
  `OAuthService::authorize_inner` -> `VendorOAuth::authorize`
  (outbound/oauth.rs) -> rmcp 3.10 `AuthorizationManager::get_authorization_url`
  -> oauth2 5.0 `AuthorizationRequest::url`. Order: response_type,
  client_id, state, code_challenge, code_challenge_method=S256,
  redirect_uri, scope (space-joined; `scopes_to_request`: the registry's
  scopes, else `offline_access` alone when the authorization server lists
  it), resource (the server URL as url::Url serializes it: rmcp's
  `oauth_resource()` falls back to its base URL, since Connect discovers on
  its own and never sets `discovered_resource`), then the app's
  `authorize_params` (sorted). The authorize endpoint is the recorded
  authorization server metadata's `authorization_endpoint`.
- redirect_uri: `OAuthService::redirect_uri` / `callback_url`: the host's
  `/v1/oauth/callback`; on dev (public `connect.dev.macro.com`) the legacy
  `https://connect-dev.macro.com/v1/oauth/callback` for the
  `legacyCallbackApps` (infra/Pulumi.dev.yaml: slack, dialpad); a DCR client
  of an app with `consent_revokes` gets `/v1/oauth/callback/{partition}`.
- client_id: own and DCR clients are `{client_id}` (encrypted Pulumi config,
  or assigned at registration); CIMD is the host's
  `/v1/oauth/client-metadata.json` URL, or
  `/v1/oauth/clients/{partition}/client-metadata.json` for apps with
  `consent_revokes`.
- Zendesk, a deliberate difference from Connect: Connect's `byo =
  "required"` sent each Zendesk account's own client. The Macro-only service
  has no per-connection clients, so the golden pins the service's CIMD
  client (the host's `/v1/oauth/client-metadata.json` URL) instead; Zendesk
  must accept CIMD before `zendesk-mcp` connects (GAPS.md).

Placeholders, never percent-encoded: `{state}`, `{code_challenge}`,
`{client_id}`, `{partition}` (Connect's per-customer hash, 32 hex digits)
and `{subdomain}` (Zendesk's, recorded for the account macro-10283).
Query values are encoded as url's form_urlencoded does (`*-._` and
alphanumerics kept, space as `+`, the rest `%XX`).

Hosts: one directory per public origin, each as that origin's deployment
saw it: `connect.macro.com` (prod), `connect.dev.macro.com` (dev as
deployed, with the legacy callback apps) and `connect-dev.macro.com` (a
deployment whose own origin is the legacy host). One file per Connect row
kind, `<app_id>.txt` (`<app>@api.txt` for `<app>:api`), plus
`client-metadata.json` as main.rs `client_metadata_document` writes it.

Usage: generate.py <macro-connect checkout> [<commit>]  (default 30d466b)
"""

import json
import os
import subprocess
import sys
import tomllib
from urllib.parse import urlsplit

COMMIT_DEFAULT = "30d466b"
HOSTS = ["connect.macro.com", "connect.dev.macro.com", "connect-dev.macro.com"]
# infra/Pulumi.dev.yaml legacyHost / legacyCallbackApps, on dev only.
LEGACY = {"connect.dev.macro.com": ("connect-dev.macro.com", ["slack", "dialpad"])}
# Zendesk's recorded account; its subdomain becomes a placeholder.
ZENDESK_RECORDED = "macro-10283"
SAFE = set(b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789*-._")


def enc(value):
    """url::form_urlencoded::byte_serialize, keeping `{name}` placeholders."""
    out = []
    i = 0
    while i < len(value):
        if value[i] == "{":
            j = value.index("}", i)
            out.append(value[i : j + 1])
            i = j + 1
            continue
        for b in value[i].encode():
            if b in SAFE:
                out.append(chr(b))
            elif b == 0x20:
                out.append("+")
            else:
                out.append("%%%02X" % b)
        i += 1
    return "".join(out)


def url_with(base, pairs):
    query = "&".join(f"{enc(k)}={enc(v)}" for k, v in pairs)
    return f"{base}?{query}"


def url_string(url):
    """url::Url::to_string for the server URLs in the registry: an empty
    path becomes `/`."""
    parts = urlsplit(url)
    return url if parts.path else url + "/"


class Repo:
    def __init__(self, path, commit):
        self.path, self.commit = path, commit

    def show(self, rel):
        return subprocess.run(
            ["git", "-C", self.path, "show", f"{self.commit}:{rel}"],
            check=True,
            capture_output=True,
        ).stdout

    def ls(self, rel):
        out = subprocess.run(
            ["git", "-C", self.path, "ls-tree", "--name-only", f"{self.commit}:{rel}"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        return out.split()


def callback(host, app_id):
    legacy = LEGACY.get(host)
    if legacy and app_id in legacy[1]:
        return f"https://{legacy[0]}/v1/oauth/callback"
    return f"https://{host}/v1/oauth/callback"


def api_url(host, app, api):
    pairs = [
        ("response_type", "code"),
        ("client_id", "{client_id}"),
        ("redirect_uri", callback(host, app["id"])),
        ("state", "{state}"),
    ]
    scopes = api.get("scopes", [])
    param = api.get("scope_param", "scope")
    for k, v in sorted(api.get("authorize_params", {}).items()):
        if not (scopes and k == param):
            pairs.append((k, v))
    if scopes:
        pairs.append((param, api.get("scope_separator", " ").join(scopes)))
    return url_with(api["authorization_url"], pairs)


def mcp_url(host, app, metadata):
    server = app["mcp_url"]
    if app["id"] == "zendesk":
        server = server.replace("{tenant}", ZENDESK_RECORDED)
    elif "{tenant}" in server:
        # datadog: rows without a tenant are the registry's legacy site (US1),
        # the only one besides US5 (datadog_us5) with recorded metadata.
        server = server.replace("{tenant}", app["tenant"]["legacy"])
    asm = metadata["authorization_server"]
    reg = app["client_registration"]
    per_customer = "consent_revokes" in app
    legacy = LEGACY.get(host)
    is_legacy = bool(legacy and app["id"] in legacy[1])
    # Zendesk (`byo = "required"`) falls through to CIMD on purpose: Connect
    # sent the account's own client, the Macro-only service has none
    # (module docstring, GAPS.md).
    if reg == "own_app":
        client_id, redirect = "{client_id}", callback(host, app["id"])
    elif reg == "cimd" and asm.get("client_id_metadata_document_supported"):
        path = (
            "/v1/oauth/clients/{partition}/client-metadata.json"
            if per_customer
            else "/v1/oauth/client-metadata.json"
        )
        client_id, redirect = f"https://{host}{path}", callback(host, app["id"])
    elif reg == "dcr" and asm.get("registration_endpoint"):
        client_id = "{client_id}"
        if per_customer and not is_legacy:
            redirect = f"https://{host}/v1/oauth/callback/{{partition}}"
        else:
            redirect = callback(host, app["id"])
    else:
        raise SystemExit(f"{app['id']}: Connect would refuse ({reg}, no support)")
    scopes = app.get("scopes", [])
    if not scopes and "offline_access" in (asm.get("scopes_supported") or []):
        scopes = ["offline_access"]
    pairs = [
        ("response_type", "code"),
        ("client_id", client_id),
        ("state", "{state}"),
        ("code_challenge", "{code_challenge}"),
        ("code_challenge_method", "S256"),
        ("redirect_uri", redirect),
    ]
    if scopes:
        pairs.append(("scope", " ".join(scopes)))
    pairs.append(("resource", url_string(server)))
    pairs.extend(sorted(app.get("authorize_params", {}).items()))
    endpoint = asm["authorization_endpoint"]
    if app["id"] == "zendesk":
        endpoint = endpoint.replace(ZENDESK_RECORDED, "{subdomain}")
        pairs = [(k, v.replace(ZENDESK_RECORDED, "{subdomain}")) for k, v in pairs]
    return url_with(endpoint, pairs)


def metadata_document(host):
    client_id = f"https://{host}/v1/oauth/client-metadata.json"
    doc = {
        "client_id": client_id,
        "client_name": "Macro Connect",
        "redirect_uris": [client_id.replace("/client-metadata.json", "/callback")],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    }
    return json.dumps(doc, separators=(",", ":"), sort_keys=True)


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    repo = Repo(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else COMMIT_DEFAULT)
    here = os.path.dirname(os.path.abspath(__file__))
    apps = []
    for app_id in repo.ls("registry/apps"):
        app = tomllib.loads(repo.show(f"registry/apps/{app_id}/app.toml").decode())
        if app["status"] == "live":
            apps.append(app)
    for host in HOSTS:
        out = os.path.join(here, host)
        os.makedirs(out, exist_ok=True)
        for name in os.listdir(out):
            os.remove(os.path.join(out, name))
        for app in apps:
            api = app.get("api")
            if api and api.get("serves_mcp"):
                url = api_url(host, app, api)
            else:
                rel = f"tests/vendor_observations/{app['id']}/metadata.json"
                url = mcp_url(host, app, json.loads(repo.show(rel)))
            with open(os.path.join(out, f"{app['id']}.txt"), "w") as f:
                f.write(url + "\n")
            if api and not api.get("serves_mcp"):
                with open(os.path.join(out, f"{app['id']}@api.txt"), "w") as f:
                    f.write(api_url(host, app, api) + "\n")
        with open(os.path.join(out, "client-metadata.json"), "w") as f:
            f.write(metadata_document(host) + "\n")
    print(f"{len(apps)} live apps, {len(HOSTS)} hosts, from {repo.commit}")


if __name__ == "__main__":
    main()
