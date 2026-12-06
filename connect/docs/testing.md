# Testing

How Connect is tested, so that "done" means mergeable without a person
checking again. Eight layers; each proves something the one before it can't.

| Layer | Runs | Talks to | Proves |
| --- | --- | --- | --- |
| Unit | `main` (Main Tests) | nothing, or a local Postgres | One function or route does what it says. |
| Mock-vendor integration | `main` (Main Tests) | mock vendors on 127.0.0.1 | Each live app's whole OAuth lifecycle works against a server that behaves like its vendor. |
| Local stack | `main` (Connect tests) | Connect and mock vendors over local HTTP | The real Connect binary completes consent, token export, MCP reads, refresh, and failure recovery for each mocked app. |
| Fuzz and differential fuzz | `main` (Main Tests), briefly | mock vendors on 127.0.0.1 | Connect's OAuth code holds up under event orders and responses nobody wrote a test for. |
| Nightly | 06:00 UTC | mock vendors on 127.0.0.1 | The same fuzzing, run long enough to find rare failures. |
| Scheduled live check | on a schedule, outside CI | real vendors, through Connect | Real consents still work today: refresh, tool list, one read. |
| Ad hoc live check | by an agent, per app | real vendors, through Connect | One app works end to end from a fresh consent. |
| Macro end to end | by hand, before a cutover step | Macro dev's agent, through Connect, to real vendors | Macro's own client and agent can read through every connected app. |

**Real vendors are never fuzzed.** Fuzzing, and every test CI runs, sends
requests only to mocks on 127.0.0.1. Real vendors get the live checks' few
ordinary, read-only requests and `connect/tooling/calibrate.sh`'s polite ones, and
nothing else. No test credential, generated input, or load goes to a vendor.

## Running things locally

### Local stack

The local stack runs Connect against mock vendors. Real vendors are never
contacted.

```sh
just connect-local up [app ...]     # keep the stack running for browser use
just connect-local check [app ...]  # start, check, and stop the stack
```

`up` prints Connect's base URL, a local-only customer key, and the mock
manifest path. Create a connect session with that key and
`http://localhost:3000` as the redirect origin. Open its `connect_url` in a
browser and consent on the mock vendor page. Ports are chosen automatically
unless `CONNECT_PORT` or `CONNECT_LOCAL_DB_PORT` is set. Ctrl-C stops the stack.

`check` gives every scenario a fresh user and proves, per app: consent and
the callback, an active connection, token export, MCP `initialize`,
`tools/list` and a read through the gateway, and, where the profile issues
expiring refreshable tokens, refresh on the vendor's 401, a dead refresh token
in the vendor's own words (Attio's `invalid_request`) as 409 `needs_reauth`, a
grant issued to another client (Google's `unauthorized_client`) as the same,
and a token endpoint outage as 502 with the connection still active; then a
grant revoked at the vendor. One `PASS|FAIL <app>` line each, naming the first
failing step, and the live check's `--json` report shape. The whole catalog
runs in about 15 seconds once built.
To add a scenario, add it to `crates/connect_integration/src/mock_stack.rs` and
select it from the vendor profile; keep its user independent of other
scenarios.

`just connect-test` runs every `connect_*` package under nextest on a
throwaway PostgreSQL 17, or on the server `CONNECT_DATABASE_URL` names, if
set; its arguments go to nextest. PR CI doesn't run Connect's tests: run
them, and `just connect-local check`, before pushing. On `main`, Main Tests
runs the packages and `.github/workflows/connect_tests.yml` the mock stack.

```sh
just connect-test                                     # every Connect package
just connect-test vendor_mock_test                    # mock-vendor integration
just connect-test fuzz_test                           # fuzz and differential fuzz
just connect-test -E 'package(connect_integration)'   # the live check's own unit tests
```

## Unit

Tests sit beside the code in `test.rs` files. `crates/connect_server/src/oauth_test.rs`
shows how a test drives Connect's router with `wiremock` standing in for a
vendor.

## Mock vendors

`crates/connect_vendor_mock` runs one stateful mock per live app: its OAuth
server and its MCP (or API) endpoint, on a local port. A mock is driven by the
app's profile, `crates/connect_vendor_mock/profiles/<app>.toml`, and nothing in a profile is
invented. Each value comes from one of:

- `crates/connect_vendor_mock/observations/<app>/metadata.json` and `token_error.json`:
  what the vendor's public endpoints really answered, recorded by
  `connect/tooling/calibrate.sh`;
- `crates/connect_vendor_mock/observations/<app>/docs.json`: facts from the vendor's own
  documentation, with the URLs read.

`crates/connect_server/src/vendor_mock_test.rs` takes every live app through
its lifecycle against its mock: connect, token export, refresh (rotation and
its grace period where the vendor rotates), a forgotten DCR client, a revoked
grant, rate limits, and the vendor's own error shapes.

### Recalibrating

`connect/tooling/calibrate.sh [app ...]` records the observations again from the real
vendors, then prints `git diff --stat`. A person runs it and reads the diff: a
change means the vendor moved, so update the profile to match and see which
tests now fail. It sends one request of each kind per vendor, one at a time,
2 seconds apart, with a User-Agent naming Macro Connect, and no credentials
(the refused refresh uses a fake client ID and token). `--dry-run` lists what
it would ask. It refuses to run in CI or with the fuzz variables set.

## Fuzz and differential fuzz

`crates/connect_server/src/fuzz_test.rs` generates sequences of lifecycle
events and vendor faults (the mock's `Fault` switches, clock jumps, raw token
responses) and runs them through Connect against the mocks. Fuzzing checks
what must always hold: no panic, no 500 for a vendor's bad answer, no token in
an error or a log. Differential fuzzing runs the same sequence and compares
Connect's view of each connection with the mock vendor's own record of the
grant: they must agree on whether it is usable.

Two variables control it:

- `CONNECT_FUZZ_ITERS`: iterations per fuzz test. Small by default so Main Tests stays
  fast; the nightly uses 20000.
- `CONNECT_FUZZ_SEED`: the seed. A failing test prints the seed it used.

### Replaying a failure

Take the seed and iteration count from the failed run's log (the nightly
prints both in its "Choose the fuzz seed" step and again when it fails):

```sh
CONNECT_FUZZ_SEED=<seed> CONNECT_FUZZ_ITERS=<iters> just connect-test fuzz_test
```

Same seed, same sequence. Fix the bug, then keep the failing sequence as an
ordinary test in `vendor_mock_test.rs` so Main Tests runs it. To replay in CI
instead, run the Nightly workflow by hand with the seed.

## Nightly

`.github/workflows/connect_nightly.yml` runs the whole suite daily at 06:00 UTC with
`CONNECT_FUZZ_ITERS=20000` and `CONNECT_FUZZ_SEED` set to the run's ID. It has
no secrets and makes no request to a vendor.

### Known bugs

A test marked `#[ignore = "connect bug: ..."]` is a bug Connect has today:
the mock does what the vendor does and Connect gets it wrong. Main Tests skips them;
the nightly runs them all with `connect/tooling/known-bugs.sh` and fails if any one
*passes*, because then its bug is fixed and the test belongs back in the regular
suite: remove the `#[ignore]` in the PR that fixes it. Run it locally the same
way; with no known bugs it passes. Only that reason counts: a test ignored for
anything else (`pages_test::dump_pages` writes the site's pages to
`target/site`, run by hand) isn't a bug, and the script doesn't run it. A bug report is a Macro task, never only
an ignored test.

## Live check

A mock proves Connect handles what a vendor did when it was recorded. Only a
real read proves the connection works now. The live check is a mode of the
integration runner (`crates/connect_integration`):

```sh
export CONNECT_IT_CUSTOMER_KEY=...   # Macro dev's customer key (Tod: CONNECT_MACRO_DEV_CUSTOMER_KEY); never on a command line or in a log
cargo run --quiet -p connect_integration -- --live \
  --base-url https://connect-dev.macro.com --user <external user id> [--app <id> ...] [--json]
```

Without `--app` it checks every app that is `live` in the registry. For each
app, for that user:

1. Look up the connection. None: `SKIP`. A missing consent is a gap in
   coverage, not a failure, but it is counted and named again in a `WARNING`
   line at the end. `needs_reauth`: `FAIL`, the same as a grant that dies in
   step 2, so a dead test connection stays red until someone consents again
   (until 2026-11-19 it was a `SKIP`, and Netlify's sat dead for six days).
   An `[api_key]` app (Granola) connected without its key, active and
   listed with `access` `[mcp]` only, has no API leg to export: its export
   answers 409 `needs_reauth` by design, though nothing died. It skips steps
   2 and 4 and is a `SKIP` when step 3 passes (named in the warning, like a
   missing consent), a `FAIL` when it doesn't. Until 2026-11-23 it was a
   `FAIL`, and reset M3's clock for a grant that worked.
2. Export the access token. This is where Connect refreshes a due token; the
   check reports whether the expiry moved. A connection that was active and
   whose export now says `needs_reauth` is a `FAIL`: the vendor refused the
   refresh.
3. Through Connect's MCP gateway: `initialize`, `tools/list`, and one
   read-only tool call from the `READ_TOOLS` table in `src/live.rs`. The tool
   is called only if the server lists it, does not mark it as writing, and
   takes the table's arguments; otherwise, or with no entry, `tools/list`
   counts as the read and the line says so. API connectors (`google_drive`) go
   the same way: the gateway serves their MCP.
4. For an API connector, or an app whose API takes the user's key
   (`[api_key]`, Granola), one read of the vendor's own API with the exported
   token and nothing of Connect's, from the `API_READS` table in
   `src/live.rs`: the token has to work next to the MCP. A refusal is a
   `FAIL` naming the status; a pass adds `, api <host> ok` to the line and
   `api_read` to the JSON row. A unit test fails until every live API
   connector and `[api_key]` app has an entry.

Output is one `PASS|FAIL|SKIP <app>: <reason>` line per app and a
`SUMMARY pass=N fail=N skip=N` line. Exit status is 1 on any `FAIL`, else 0.
It never prints a token, the customer key, or anything a vendor wrote: a
`FAIL` reason is a status and an error code (`tools/call: JSON-RPC error
-32602`, `list_teams answered isError`), redacted and cut to 200 characters.
The key is read from the environment only; there is no flag for it.

### The `--json` report

`--json` prints this to stdout instead. The scheduler that runs the check
parses it, so the shape is a contract: change it only together with that
scheduler.

```json
{
  "base_url": "https://connect-dev.macro.com/",
  "user": "macro|connect@macro.com",
  "checked_at": "2026-11-10T23:03:02Z",
  "apps": [
    {"app": "github", "result": "pass", "reason": "token refreshed, 40 tools, get_me ok", "refreshed": true, "read": "get_me"},
    {"app": "notion", "result": "skip", "reason": "no connection: this user has not consented", "refreshed": null, "read": null}
  ],
  "pass": 1,
  "fail": 0,
  "skip": 1
}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `base_url` | string | The Connect checked. |
| `user` | string | The external user ID checked. |
| `checked_at` | string | When the run started, RFC 3339, UTC. |
| `apps[].app` | string | The app ID. |
| `apps[].result` | `"pass"`, `"fail"`, or `"skip"` | |
| `apps[].reason` | string | The same text as the line output; at most 200 characters, redacted. |
| `apps[].refreshed` | `true`, `false`, or `null` | Whether the token export moved the expiry: a refresh happened. `null` when unknown or the export was not reached. |
| `apps[].read` | string or `null` | What was read: a tool name, or `"tools/list"`. `null` when nothing was. |
| `pass`, `fail`, `skip` | number | Counts of `apps` by result. |

### Scheduled and ad hoc

- **Scheduled**: a scheduler outside this repository runs the command with
  `--json` every six hours against dev and against prod
  (`https://connect.macro.com`), on consents `connect@macro.com` gave earlier,
  and reports any `fail` and any `skip`. Prod's consents live under their own
  customer, "Connect Check", so Macro's prod key keeps reading 0 users. It is
  not part of CI: it needs a customer key and talks to real vendors.
- **Ad hoc**: the [`connect-live-check`](../../.agents/skills/connect-live-check/SKILL.md)
  skill. An agent gives a real consent as `connect@macro.com` in Connect's
  browser, in a test workspace from [`test-accounts.md`](test-accounts.md),
  with the narrowest read access, then runs the command for that app.

Both read only `connect@macro.com`'s test workspaces, and call only read tools.

## Signup, scripted

`bun connect/tooling/signup-check.ts --base-url https://connect.dev.macro.com --app
<id> [--redirect-origin <origin>] [--email <address>] [--inbox <address>]
[--tool <name> --arguments '<json>']` is a new company from
nothing, the way an agent finds it: it reads `/llms.txt` and fails unless the
signup call is there, signs up with an email alone (the address in `CONNECT_SIGNUP_PROBE_INBOX`,
Connect's read-only test inbox at AgentMail, unless `--email` says otherwise;
without that variable `--email` and `--inbox` are required;
named `Signup check <time>`), and checks the account is self-serve, unproven
(`email_verified: false`), and has no redirect origins. Then:

- `gate`: `POST /v1/connect-sessions` answers 403 `email_unverified`.
- `mail`: it polls the AgentMail inbox (`--inbox`, default
  `CONNECT_SIGNUP_PROBE_INBOX`; `AGENTMAIL_API_KEY` from the environment, read
  only) every 5 s for "Confirm your email for Macro Connect" to the signup
  address, sent since signup began, and takes the one
  `<base>/verify?token=...` link from it.
- `verify`: the link answers 200 and the account says `email_verified: true`.

Then it opens a connect session with no `redirect_url` and prints
`CONNECT_URL <url>`, waits for the user's consent (a person or an agent opens
that URL as the user and lands on Connect's `/connected` page; nobody uses an
operator key), and calls `initialize`, `tools/list`, and the tool through the
gateway with the key it was given. With `--redirect-origin`, it signs up with
that origin and sends the user back to it instead. One `PASS signup: customer
<id>, key <prefix>..., email verified, <app> connected, <n>
tools, <tool> ok` line, or `FAIL signup: <step>:
...` naming the step and an HTTP status; it never prints the key, the token,
or the link. It needs a deployment with signup open,
which is dev only, and a CIMD or DCR app unless the script's customer
registers its own client first.

### Signup by hand

`curl -d email=you@example.com https://connect.dev.macro.com/v1/signup`
answers 201 with the account, its key id, and the secret, shown once, and
mails the address a link, `<base>/verify?token=...` ("Confirm your email for
Macro Connect"). Until the link is followed the key gets 403
`email_unverified` on connect sessions, token exports, and the MCP gateway;
`GET /v1/account` works, and `POST /v1/account/email/verification` mails a
fresh link. The same form is a page at `/signup`. Both are open on dev only;
prod answers 404.

## The public catalog

`/catalog` and `/v1/catalog` are rendered from the registry compiled into the
binary. `connect/tooling/catalog-sync.ts <base-url> --stack <dev|prod>` compares what
a deployment serves, JSON and page, with `crates/connect_registry/apps` at the checked-out
commit (ids, names, statuses, one row per app in the right section; a stack's
`previewApps` count as live there). `infra/stacks/macro-connect/deploy.sh` runs it after each
deploy, so a Deploy run fails when the public catalog isn't the registry.

## Macro end to end

The live check speaks to Connect the way Connect's own runner does. Macro's
agent speaks to it through Macro's client, which is a different MCP library
on a different protocol version, so a green live check doesn't prove Macro
works. `connect/tooling/macro-e2e.ts` does: it runs on Macro dev as a user with the
`macro-connect` flag and, for each live app:

1. has Macro record the user's grant through Macro's own endpoints
   (`/pipedream/mcp/token`, then `/pipedream/mcp/connect/complete`), the calls
   its settings page makes. No grant at Connect: `SKIP`. Giving one is a
   consent in Macro dev's settings, as a person would;
2. starts a Macro agent session and has the agent run one read through the
   app: the tool from the live check's `READ_TOOLS` table, or `tools/list`
   where the table has none;
3. reads the session's log for that call's result.

Macro type-checks an agent's program strictly before running it, so the
probe is typed against `CodeContext` and Macro's SDK; one it refuses reports
`Macro refused the probe: it doesn't type-check`.

```sh
export MACRO_E2E_API_KEY=...   # a Macro dev user API key (Tod: CONNECT_MACRO_DEV_USER_API_KEY); never on a command line
bun connect/tooling/macro-e2e.ts [--app <id> ...] [--json]
```

Output is the live check's: `PASS|FAIL|SKIP <app>: <reason>` and a `SUMMARY`
line, exit 1 on any `FAIL`. The first line, `ROUTE connect|pipedream`, is the
side Macro routes this user to. The run stops if it isn't Connect. It prints
no key, no connect link, and nothing a vendor wrote: the agent's code returns
counts and flags only. Dev only; the script refuses another Macro. Each app
costs one agent turn on Macro dev, so it runs by hand before a cutover step,
not on a schedule.

First run, 2026-11-12: 25 passed and 7 failed (GitHub, Gmail, Calendar, Docs,
Sheets, Datadog, Zendesk) while the live check passed all 32. The gateway was
dropping the `Mcp-Method` headers MCP 2026-07-28 requires (#211); the seven
still fail after that fix, and [the roadmap](roadmap.md#m5-readiness-gate-for-macros-cutover)
has where that stands.

Two other modes, for a [rollback](runbooks/prod.md#rolling-a-user-back):
`--route-only` prints the `ROUTE` line and stops, and `--expect pipedream`
runs the same read through the user's Pipedream connections and fails any app
Macro serves another way.

## M6 readout

[M6](roadmap.md#m6-macros-users-on-connect)'s numbers, read for a stack over the
last 7 full UTC days, each against its bar:

```sh
export CONNECT_CUSTOMER_KEY=...   # Macro's customer key on that stack; never on a command line
bun connect/tooling/m6-readout.ts --stack prod [--pipedream-users N] [--days 7] [--json]
```

- **Gateway 5xx**: `PASS` when every day is under 0.5%. Counted as the
  `<stack>-5xx-rate` alarm counts it (target and ALB 5xx over requests on the
  ALB); the script reads the alarm's own metrics, so
  [`infra/stacks/macro-connect/alerts.ts`](../../infra/stacks/macro-connect/alerts.ts) stays the one definition.
- **Refresh failures**: `PASS` when every day is under 2%: `grant refresh
  failed` over `ok` plus `failed`, from the `<stack>-refresh-failures` alarm's
  metrics. A vendor that's down (`grant refresh unavailable`, retried every
  minute) isn't a failure here.
- **Active users**: Macro's users with an active connection to a kept app
  ([keep or cut](catalog.md#keep-or-cut-2026-11-04), read from that table),
  against Pipedream's billed active users. It also prints users with any active
  connection and the customer summary's `users`, which counts `needs_reauth`
  users too, so it isn't the bar. Pipedream's billed number is on Pipedream's
  billing page, which only Eric can open, so it's `--pipedream-users`; without
  it the line is `UNKNOWN`.

Exit 0 when all three pass, 1 when any fails or is unknown, 2 when it couldn't
read. Read only: CloudWatch `describe-alarms` and `get-metric-data`, and GETs
on the customer API; it prints counts, never a user id. "With every cohort
moved" and M6's third line (Macro bug reports) are not in it: who has moved is
Eric's call, and bug reports live in Macro.

## Load run

`--load` sends the gateway MCP `tools/list` at a fixed rate and reports status
counts and latency percentiles. It is open-loop: a slow Connect shows up as
latency, not as a lower rate. It exits 1 on any 5xx or transport error, or a
p99 of a second or more.

```sh
export CONNECT_IT_CUSTOMER_KEY=...   # dev's key; never on a command line
cargo run --quiet --release -p connect_integration -- --load \
  --base-url https://connect-dev.macro.com --user 'macro|connect@macro.com' \
  --app google_drive --app slack --rps 20 --duration-secs 600 [--json]
```

Dev only, and API connectors only: Connect answers their `tools/list` itself,
so the number is Connect's own latency and no load reaches a vendor. The
runner refuses any other app without `--allow-vendor-mcp`, which is for a
vendor mock and nothing else. The size to beat is three times Macro's peak:
Macro prod's `forward` spans to Pipedream's MCP host, busiest ten minutes of
the last seven days (346 on 2026-11-11, 0.6 a second). Measure it again before
a run that matters. What it doesn't cover: many users' grants at once (dev has
a handful) and the proxy path to a vendor's MCP; `load_test::cutover_load`
covers those against mocks in Main Tests.

## Adding an app

An app's `status` becomes `live` only when all three exist:

1. **Observations**: `crates/connect_vendor_mock/observations/<app>/metadata.json` and
   `token_error.json` from `connect/tooling/calibrate.sh <app>`, and `docs.json` from
   the vendor's documentation.
2. **Profile**: `crates/connect_vendor_mock/profiles/<app>.toml`, every value sourced from
   the observations or the docs, so the mock-vendor and fuzz tests cover the
   app.
3. **A live check pass**: the `connect-live-check` skill, with the result in
   the app's Conformance row in [`catalog.md`](catalog.md). Add the app's
   read-only tool to `READ_TOOLS` while you are there.

`connect-add-app` covers the registry entry itself.
