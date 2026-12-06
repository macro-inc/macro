# Autodesk: local end to end

How to prove the Autodesk work on one machine: Connect serving `autodesk`
from the vendor mock, Macro's local stack pointed at that Connect, a local
user connecting Autodesk, the Fusion import running, and a `.f3d` file
document opening to "No preview available". Then the same against a real
Autodesk account, once one exists.

Written 2026-12-03 from the code as it stood that day. Nothing here has been
run: the builders' code was not finished. Each step says what it rests on.
`UNVERIFIED` marks an assumption nobody has checked; `SPEC` marks code that
is in the builders' briefs but was not written when this was.

Paths starting `macro:` are in the Macro repository (read at `d12ae86ab7`);
the rest are in this one (read at `e874b59` plus the Connect builder's
checkout).

## What can be proved today, and what is in the way

| Part | Without a real Autodesk account | Needs |
| --- | --- | --- |
| A. Connect alone: consent, token export, the six MCP tools, a download | Yes, against the vendor mock | The mock's APS endpoints (written, uncommitted) and its Autodesk profile (SPEC) |
| B. Macro lists Autodesk and a local user connects it through local Connect | Yes | The flag stub below; container-to-host networking (UNVERIFIED) |
| C. The import reads the tree, downloads, and a `.f3d` document lands | **Not as briefed.** Three gaps, below | Gaps 1 and 2 closed in Macro, or a real account (part D) |
| D. Everything against real Autodesk | No | An Autodesk account and APS app (blocked on hCaptcha) |

### Gaps that block part C

Macro calls Autodesk itself, with the token Connect exports
(`macro:crates/connectors/src/outbound/macro_connect/vendor.rs:213`). A token
from the mock means nothing to the real `developer.api.autodesk.com`, so
Macro's reader has to be pointed at the mock too. As briefed it cannot be:

1. **No base URL override in `import_fusion`.** The brief fixes
   `https://developer.api.autodesk.com`, as Attio's reader fixes its host
   (`macro:crates/import_attio/src/outbound/client.rs:34`). The local run
   needs a typed URL in `macro_service_urls` (the macro at
   `macro:crates/macro_service_urls/src/lib.rs:247` gives every entry an
   `OVERRIDE_<NAME>` variable; `OVERRIDE_GMAIL_API_URL` is the precedent for
   an emulator). Proposed: `AutodeskApiUrl`, so `OVERRIDE_AUTODESK_API_URL`.
2. **Signed URLs are `https` only.** `SignedUrl::parse`
   (`import_fusion/src/domain.rs:184` in the Macro builder's checkout)
   refuses the mock's `http://127.0.0.1:…` URL. Connect's own connector
   already has the rule that fits: HTTPS, or the same origin as the APS base
   it was given (`fetchable`,
   `crates/connect_api_connectors/src/domain/autodesk.rs` in the
   Connect builder's checkout). Macro needs the same.
3. **The mock's signed URL is not reachable from a container.** Macro's
   services run in Docker; the mock binds `127.0.0.1`
   (`crates/connect_vendor_mock/src/server.rs:114`) and its
   `signeds3download` answer names its own origin,
   `http://127.0.0.1:<port>/mock-signed-s3/…` (`server/aps.rs`, called with
   `self.origin` from `server/drive.rs:146`; Connect builder's checkout,
   uncommitted). No code change is needed if the mock's port is made to
   answer on the container's own loopback: step B3 does that with two
   forwards. The other way is for the mock to name the `Host` it was asked on.

Gaps 1 and 2 are Macro code, outside the briefs. Gap 3 is a workaround in
this runbook.

Until those land, part C is covered by `cargo test -p import_fusion -p import`
against fakes, and by part D.

## A. Connect against the vendor mock

Rests on: `connect/tooling/local.sh`, `connect/docs/testing.md` "Local stack",
`crates/connect_server/src/vendor_mocks.rs`.

How mock mode works: `connect-vendor-mocks` starts one mock per profile in
`crates/connect_vendor_mock/profiles/` and writes a manifest; `connect_api` reads it from
`CONNECT_VENDOR_MOCKS` (`crates/connect_server/src/config.rs`), serves only
the apps in it, each as `live` whatever its registry status
(`vendor_mocks.rs:54-70`), with the mock's fixed own-app client
(`vendor_mocks.rs:109`), and points `AutodeskApi` at the mock's origin
(`with_base_url`, wired in `vendor_mocks.rs` `api_clients`; Connect
builder's checkout). Mock mode refuses a KMS key, a non-loopback
`CONNECT_PUBLIC_URL`, and `CONNECT_PREVIEW_APPS` (`crates/connect_server/src/config.rs`).

### A1. The automatic check

```sh
cd ~/macro-connect            # a checkout with the Connect PR's branch
connect/tooling/local.sh check autodesk
```

Expect `PASS autodesk` and `Local stack check: Ns`. It starts PostgreSQL 17
from `docker-compose.yml`, the mock, and Connect, then for a fresh user:
consent and callback, an active connection, token export, MCP `initialize`,
`tools/list`, one read (`list_hubs`, from `READ_TOOLS` in
`crates/connect_integration/src/live.rs`, SPEC), refresh on the mock's 401,
dead refresh token as 409 `needs_reauth`, and a revoked grant. Which refresh
scenarios run depends on the profile (`mock_stack.rs:55-72`): APS rotates
refresh tokens, so the profile should set `refresh = "rotating"` and
`access_token_lifetime_seconds = 3600` (SPEC,
`crates/connect_vendor_mock/profiles/autodesk.toml`).

### A2. Keep it running, by hand

Fix the ports so part B can name them:

```sh
CONNECT_PORT=8080 CONNECT_LOCAL_DB_PORT=55460 connect/tooling/local.sh up autodesk
```

(`ss -ltn | grep -E ':(8080|55460)\b'` first; pick others if taken.) It
prints three lines (`connect/tooling/local.sh:150-152`):

```
Connect: http://localhost:8080/
Local-only customer key: ck_…
Mock manifest: /tmp/tmp.XXXX/manifest.json
```

Keep the key out of shell history: `read -rs CK` and paste it. Then:

```sh
C=http://localhost:8080
U=local-user-1

# 1. A connect session (the customer "local" allows http://localhost:3000).
curl -s -X POST $C/v1/connect-sessions -H "Authorization: Bearer $CK" \
  -H 'content-type: application/json' \
  -d "{\"external_user_id\":\"$U\",\"app_id\":\"autodesk\",\"redirect_url\":\"http://localhost:3000/done\"}"
```

Open the answer's `connect_url` in a browser on this machine and consent on
the mock vendor's page. The browser ends at
`http://localhost:3000/done?status=…&app_id=autodesk`; nothing listens there
and that is fine. (From another machine, forward 8080 and the mock's port,
which is in the manifest: `jq -r .apps.autodesk.origin <manifest>`.)

```sh
# 2. The connection is active.
curl -s $C/v1/users/$U/connections -H "Authorization: Bearer $CK"

# 3. The token Macro would get.
curl -s $C/v1/users/$U/connections/autodesk/token -H "Authorization: Bearer $CK" | jq 'keys'

# 4. The MCP Connect serves over APS.
mcp() { curl -s -X POST $C/v1/users/$U/mcp/autodesk -H "Authorization: Bearer $CK" \
  -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' -d "$1"; }
mcp '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"curl","version":"0"}}}'
mcp '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
mcp '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_hubs","arguments":{}}}'
```

UNVERIFIED: whether the gateway wants an `Mcp-Session-Id` header after
`initialize` for an API connector; if `tools/list` is refused, send the one
`initialize` returned. `check` (A1) does this exchange for certain.

Expect six tools: `list_hubs`, `list_projects`, `list_folder_contents`,
`get_item`, `get_download_url`, `download_file`. The mock holds one hub
(`a.mock-hub-1`), one project (`a.mock-project-1`), one folder and one Fusion
design, "Mock bracket" (`crates/connect_vendor_mock/src/server/aps.rs`):

```sh
mcp '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"download_file","arguments":{"project_id":"a.mock-project-1","item_id":"urn:adsk.wipprod:dm.lineage:mock-item-1"}}}'
```

The result carries `name`, `file_type` (`f3d`) and `content` (base64), which
decodes to the mock's 25 bytes, `Synthetic Fusion design.` and a newline.

## B. Macro's local stack, pointed at local Connect

Rests on: `macro:docs/development/running-locally.md`, and these facts.

| What | Where | Value for this run |
| --- | --- | --- |
| Connect base URL | `ConnectApiUrl`, `macro:crates/macro_service_urls/src/lib.rs:631`; local default `http://localhost:8080`; override `OVERRIDE_CONNECT_API_URL` (`lib.rs:263`) | `http://<host-ip>:8080` (a container's `localhost` is itself) |
| Customer key | `CONNECT_CUSTOMER_KEY`: `connect_customer_key`, `macro:services/agent_harness_service/src/cognition/config.rs:163` (loaded `SCREAMING_SNAKE_CASE`, `:78`); unset means Connect is off (`:71-73`) | the `ck_…` from A2 |
| Where both are used | `connect_config`, `macro:crates/ai_tools/src/connectors_config.rs:163`, called at `cognition/config.rs:238` | |
| Consent callback | `connect_callback_url`, `connectors_config.rs:175`: `CognitionPublicUrl` + `/pipedream/mcp/connect/callback`. The stack sets `OVERRIDE_COGNITION_PUBLIC_URL` to `<frontend origin>/cognition` (`macro:tooling/xtask/crates/xtask_local/src/local/local_env.rs:113,151`) | its origin goes in Connect's redirect origins (B4) |
| The flag | `macro-connect`, read only at `macro:crates/connectors/src/domain/policy.rs:20`, cached 60 s per user (`:23`); routing at `counted_source`, `macro:crates/connectors/src/domain/resolve.rs:168` | on, by the stub (B2) |
| Flag provider | `POSTHOG_API_KEY`, `POSTHOG_HOST` (`cognition/config.rs:158,160`; `feature_flags_config`, `connectors_config.rs:212`). One `POST <host>/flags/?v=2` per load (`macro:crates/feature_flags/src/outbound/posthog.rs:87-96`). No key means nobody is flagged; a `--no-doppler` stack's placeholder key (`local_env.rs:733`) fails every read, which counts as off | the stub's origin |
| Env layering | `--env-file` wins over Doppler and the code defaults (`macro:tooling/xtask/crates/xtask_local/src/local/env_layer.rs:1-11`) | one file, below |

There is no local switch for the flag: Macro evaluates it at PostHog, for
the user's Macro id with `environment = local` as a person property. Two
ways to get a local user on it:

- **A stub PostHog** (below): no account, no change to the real flag. It
  answers every service's flag reads, so every other flag reads off in this
  stack.
- **The real flag**: a stack with Doppler has the real project key; add a
  release condition for `environment = local` or for the local user's id to
  `macro-connect` in PostHog. That edits a production flag: Eric's call.
  UNVERIFIED what the flag's conditions are today.

### B1. The host address containers can reach

```sh
HOST_IP=$(ip -4 -o addr show docker0 | awk '{print $4}' | cut -d/ -f1)   # usually 172.17.0.1
```

UNVERIFIED on big-pickle: that the stack's containers reach the host at
`docker0`'s address (the Nix shell brings its own Docker; a firewall may
drop it). Connect listens on `0.0.0.0` (`crates/connect_server/src/run.rs`),
so nothing else is needed for it. Check after B3:
`docker exec <the agent_harness_service container> bash -c "exec 3<>/dev/tcp/$HOST_IP/8080 && echo ok"`.

### B2. The flag stub

```sh
python3 - <<'PY' &
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
BODY = json.dumps({"flags": {"macro-connect": {"key": "macro-connect", "enabled": True}},
                   "errorsWhileComputingFlags": False}).encode()
class H(BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(BODY)))
        self.end_headers()
        self.wfile.write(BODY)
    def log_message(self, *a): pass
HTTPServer(("0.0.0.0", 18556), H).serve_forever()
PY
```

The body is the shape `FlagsResponse` requires (`posthog.rs:196-215`): a
`flags` map whose entries repeat their key, and
`errorsWhileComputingFlags: false`.

### B3. Start Macro

In a Macro checkout with the importer's branch (PR 2):

```sh
MOCK_PORT=$(jq -r .apps.autodesk.origin <manifest> | sed 's/.*://')
cat > ~/fusion-local.env <<EOF
OVERRIDE_CONNECT_API_URL=http://$HOST_IP:8080
POSTHOG_API_KEY=local-flag-stub
POSTHOG_HOST=http://$HOST_IP:18556
OVERRIDE_AUTODESK_API_URL=http://127.0.0.1:$MOCK_PORT
EOF
printf 'CONNECT_CUSTOMER_KEY=%s\n' "$CK" >> ~/fusion-local.env   # the key never on a command line
chmod 600 ~/fusion-local.env

nix develop --command just run_local --instance fusion --env-file ~/fusion-local.env
nix develop --command just run_local status --instance fusion --json   # the frontend URL and proxy port
```

`OVERRIDE_AUTODESK_API_URL` is gap 1: it does nothing until the reader reads
it. Use a stack with Doppler (no `--no-doppler`): the import is driven by
the agent, which needs a real model key. UNVERIFIED: whether the
`--no-doppler` stack's model emulator can be made to call `ImportFromFusion`.

Make the mock answer at `127.0.0.1:$MOCK_PORT` inside the service's
container (gap 3), so the API base and the signed URLs it hands out are one
origin there, as they are on the host. Two forwards: host loopback to the
Docker bridge, and the container's loopback to the bridge:

```sh
socat TCP-LISTEN:18555,bind=$HOST_IP,fork,reuseaddr TCP:127.0.0.1:$MOCK_PORT &
COG=$(docker ps --format '{{.Names}}' | grep fusion | grep agent_harness)   # the cognition container
docker run -d --rm --name fusion-aps-forward --network "container:$COG" alpine/socat \
  TCP-LISTEN:$MOCK_PORT,bind=127.0.0.1,fork,reuseaddr TCP:$HOST_IP:18555
```

UNVERIFIED: the container's name, and that nothing in it holds `$MOCK_PORT`.
The second forward dies with the container: start it again after a rebuild.

On big-pickle the stack may need its own scope when the shared cgroup is
near its task limit:
`systemd-run --user --scope -p TasksMax=8000 nix develop --command just run_local --instance fusion --env-file ~/fusion-local.env`.

### B4. Let Connect redirect back to Macro

Connect refuses a session whose `redirect_url` origin is not one of the
customer's (`validate_origin`, `crates/connect_core/src/domain/models.rs`:
`https`, or `http` on localhost; an origin, no path). The stack's origin is
its frontend URL, `https://<hostname>:<proxy port>`. `PATCH /v1/account`
replaces the list, so send the old origin too:

```sh
curl -s -X PATCH http://localhost:8080/v1/account -H "Authorization: Bearer $CK" \
  -H 'content-type: application/json' \
  -d '{"redirect_origins":["http://localhost:3000","https://big-pickle:<proxy port>"]}'
```

Without it the connect step answers 400 `redirect_origin_not_allowed`.

### B5. A user, and connect Autodesk

```sh
nix develop --command just seed-scenario --instance fusion apply --file seed/scenarios/team-perms.json
```

Open a printed login link (`https://alice.localhost:<proxy port>/app/login?…`)
in a browser on this machine: the consent page is Connect's at
`http://localhost:8080` and the mock's at `http://127.0.0.1:<mock port>`, so a
remote browser needs those two ports forwarded as well. If the persona's
origin (`https://alice.localhost:<port>`) is what Macro sends as the redirect,
add it in B4 too (UNVERIFIED which origin a persona host sends; the stack's
env names the machine's hostname).

Connect it either way:

- In the app: the import dialog's "Autodesk Fusion" row (SPEC:
  `macro:apps/web/src/features/connector-import/core/catalog.ts`, `appSlug`
  `autodesk`), which starts the connect flow in a popup.
- By the route the app calls: `POST /cognition/connectors/app/autodesk/connect`
  (`macro:crates/connectors/src/inbound/axum_router.rs:129`) answers
  `{"type":"openUrl","url":…}`; open it, consent on the mock's page, land on
  `/cognition/pipedream/mcp/connect/callback`
  (`macro:crates/connectors/src/inbound/callbacks.rs:32`), then
  `POST /cognition/connectors/app/autodesk/complete` answers the connector
  (404 until the connection exists).

Proof: `GET /cognition/connectors` lists `autodesk` as connected, and on the
Connect side `curl -s http://localhost:8080/v1/users -H "Authorization: Bearer $CK"`
lists the Macro user. If Autodesk is missing from Macro's list, the flag read
failed or is cached off: wait 60 s, and look for the stub's request.

## C. The import

Needs gaps 1 and 2 closed and the forwards from B3. All SPEC (`brief-macro.md`); names may differ in the PR.

1. In the persona's chat, ask the agent: "Import my Autodesk Fusion files".
   It calls `ImportFromFusion` with `action: plan`
   (`macro:crates/import/src/inbound/toolset/import_from_fusion.rs`). The
   reader walks the mock: hubs, projects, top folders, folder contents.
2. The agent presents the plan (`PresentReview`, kind `import`): one Macro
   folder per hub, project and folder, one file per item whose type Macro
   knows, and the skipped ones (unsupported type, no stored file, over
   100 MiB) counted.
3. Approve on the card, or say yes once it is ready. The write downloads
   each file (`signeds3download`, then the signed URL with no credentials)
   and calls `WorkspaceWriter::create_file`.
4. Watch it without the agent:
   `GET /cognition/import/workspaces/fusion`
   (`macro:crates/import/src/inbound/axum_router.rs:100`; the source's string
   is SPEC) and `GET /cognition/import/state` (`:80`).
5. Open the imported `.f3d` in the mirrored folder. It opens to "No preview
   available": `f3d` is a `ThreeD` file type that no block accepts (PR 1,
   `macro:crates/model_file_type/src/lib.rs`, commit `d12ae86ab7`).
6. Plan again: nothing new is staged for a file already imported (same item
   id).

Pass means: a document "Mock bracket" of type `f3d` exists under
Mock hub / Mock project / Mock folder, its bytes downloaded from Macro are
the mock's 25, and the second plan imports nothing.

## D. Against a real Autodesk account

Blocked today: sign-up for `connect@macro.com` hits an hCaptcha image
challenge on every route, which is the human's
(`connect/docs/agent-rules.md`). Once the account exists:

### D1. The APS app (human queue, one sitting)

At `aps.autodesk.com`, signed in as `connect@macro.com`: create an app of
type Traditional Web App, with the Data Management API enabled
(UNVERIFIED: the exact names in the console). Callback URLs, all three:

| Connect | Callback URL |
| --- | --- |
| local | `http://localhost:8080/v1/oauth/callback` |
| dev | `https://connect.dev.macro.com/v1/oauth/callback` |
| prod | `https://connect.macro.com/v1/oauth/callback` |

They come from `callback_url`, `crates/connect_connections/src/domain/oauth/urls.rs`:
`CONNECT_PUBLIC_URL` + `/v1/oauth/callback`. Dev's older host
`connect-dev.macro.com` keeps the callback only for the apps in
`legacyCallbackApps` (`infra/stacks/macro-connect/Pulumi.dev.yaml:6-7`); Autodesk is not one.
UNVERIFIED: that APS takes several callback URLs on one app and an
`http://localhost` one; if not, one app per environment. The scope asked is
`data:read` (`crates/connect_registry/apps/autodesk/app.toml`).

The account also needs a Fusion hub with a design in it
(`connect/docs/test-accounts.md` gets the entry).

### D2. Credentials

Never printed, never in Doppler (vendor secrets for `own_app` entries live
in encrypted Pulumi config):

```sh
cd infra
pulumi config set --secret --path 'ownAppCredentials.autodesk.clientId'     -s macro-inc/macro-connect/dev   # value on stdin
pulumi config set --secret --path 'ownAppCredentials.autodesk.clientSecret' -s macro-inc/macro-connect/dev
```

`infra/stacks/macro-connect/index.ts:60-61` reads them; `:112-114` turns them into
`AUTODESK_CLIENT_ID` and `AUTODESK_CLIENT_SECRET` in the runtime secret,
which `load_own_apps` (`crates/connect_server/src/config.rs`) requires for
every live own app. While `autodesk` is `pending` and not previewed, no
stack asks for them (`infra/stacks/macro-connect/index.ts:49-55`), which is why the Connect PR
adds none. To serve it on dev before it is live, add `autodesk` to
`macro-connect:previewApps` (`infra/stacks/macro-connect/Pulumi.dev.yaml:16`); CI deploys on
merge. Prod: the same two keys on `macro-inc/macro-connect/prod`, and
`status = "live"` in `app.toml`. Both are Eric's to approve.

### D3. Dev: consent and live check

Consent as `connect@macro.com` in Connect's browser (the `connect-live-check`
skill), then:

```sh
export CONNECT_IT_CUSTOMER_KEY=…      # Macro dev's key, from the environment only
cargo run --quiet -p connect_integration -- --live \
  --base-url https://connect-dev.macro.com --user <external user id> --app autodesk
```

Expect `PASS autodesk: … list_hubs ok`. Then `get_download_url` on a real
design through the gateway, and fetch the URL: the bytes are the `.f3d`.

### D4. Macro's local stack against Connect dev

No mock, so no gaps 1 to 3: Macro reads the real APS over HTTPS. Differences
from part B:

- `OVERRIDE_CONNECT_API_URL=https://connect-dev.macro.com` (Macro's dev
  default, `lib.rs:633`), and `CONNECT_CUSTOMER_KEY` is Macro dev's key.
  UNVERIFIED: whether Doppler's `lcl_personal` already carries it.
- Add the stack's origin to Macro dev's customer with `PATCH /v1/account`
  on dev, sending the existing origins too. This changes a shared customer;
  remove the origin afterwards.
- The flag: the stub, or the real flag if the local user is on it.
- The local user consents with the real Autodesk account; no mock page.

Then part C as written. Pass adds: the imported file opens in Fusion when
downloaded from Macro.

### D5. Local Connect against real Autodesk

Only if dev can't be used. Without `CONNECT_VENDOR_MOCKS`, Connect loads the
whole registry and refuses to start without `<APP>_CLIENT_ID` and
`<APP>_CLIENT_SECRET` for every live own app (`crates/connect_server/src/config.rs`), so give the
others placeholders (their consents won't work; Autodesk's will):

```sh
export DATABASE_URL=postgresql://connect:connect_local_only@127.0.0.1:55460/connect   # docker compose db, port published as local.sh does
export CONNECT_DATABASE_URL=$DATABASE_URL
export CONNECT_PUBLIC_URL=http://localhost:8080/ PORT=8080
export CONNECT_LOCAL_WRAPPING_KEY=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
export CONNECT_PREVIEW_APPS=autodesk
for toml in crates/connect_registry/apps/*/app.toml; do
  grep -q '^status = "live"' "$toml" || continue
  grep -Eq '^client_registration = "own_app"|^\[api\]' "$toml" || continue
  id=$(basename "$(dirname "$toml")" | tr a-z A-Z)
  export "${id}_CLIENT_ID=unused" "${id}_CLIENT_SECRET=unused"
done
read -rs AUTODESK_CLIENT_ID; read -rs AUTODESK_CLIENT_SECRET; export AUTODESK_CLIENT_ID AUTODESK_CLIENT_SECRET
cargo run -p connect_service &
cargo run -p connect_service -- create-customer macro-local --redirect-origin https://big-pickle:<proxy port>
```

UNVERIFIED as a whole: nobody has run Connect locally against real vendors
this way. Macro then points at `http://$HOST_IP:8080` as in part B, with no
`OVERRIDE_AUTODESK_API_URL` and no socat.

## Fusion's own MCP (`autodesk_fusion`)

Nothing to run locally. Autodesk's authorization server
(`https://developer.api.autodesk.com/mcpauth`) admits CIMD client ids from an
allowlist: Connect's dev and prod ids get 403 `AUTH-001`, so no consent can
start. Autodesk was mailed on 2026-12-03 (`connect/submissions/autodesk.md`, SPEC).
When they admit us: add `autodesk_fusion` to dev's `previewApps`, consent as
`connect@macro.com`, and run the live check with `--app autodesk_fusion`
(no `READ_TOOLS` entry, so `tools/list` counts as the read). Macro's importer
does not use it.

## Tearing down

```sh
nix develop --command just run_local stop --instance fusion   # in the Macro checkout
kill %1 %2 2>/dev/null                                        # the flag stub and socat
docker rm -f fusion-aps-forward 2>/dev/null
# Ctrl-C connect/tooling/local.sh: it stops Connect and the mock and drops its database
rm ~/fusion-local.env
```
