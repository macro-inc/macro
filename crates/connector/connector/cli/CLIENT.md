# `connector client`: a mock Macro

A thin user of the connector service's private API through
`connector_client` (the client Macro uses), so anything it does an outside
integrator can copy. Code: `src/bin/connector/client.rs` and `client/`.

## Reaching the service

- `--url`, else `CONNECTOR_URL`, else `http://localhost:8080` (the
  service's default `PORT`; `local/run.sh` prints its private API's URL).
- The bearer: `--token`, else `CONNECTOR_TOKEN`, else a fresh connector
  token per call minted from `--key <connector-token.key.pem> --user
  'macro|someone@example.com'` (`ENVIRONMENT=local` only; issuer and
  audience from `CONNECTOR_TOKEN_ISSUER`/`_AUDIENCE` or `--issuer`/
  `--audience`, as for `mint-token`).

```sh
export ENVIRONMENT=local CONNECTOR_URL=http://127.0.0.1:<private port>
export CONNECTOR_TOKEN_ISSUER=connector-local-issuer CONNECTOR_TOKEN_AUDIENCE=connector-service-local
K="--key ~/.local/state/connector-local/token/connector-token.key.pem --user macro|someone@example.com"
connector client $K providers
connector client $K connections
connector client $K connect github-mcp --open      # or an MCP server's URL
connector client $K connect github-mcp --no-listen # start only; prints {id, url, expires_at}
connector client $K confirm <session> <code>       # finish it with the landing's session and confirm
connector client $K session <session>              # how a flow ended
connector client $K call <conn> GET '/v1/users/me' [--body ..] [-H name value] [--base-url-override https://host]
connector client $K mcp <conn> tools
connector client $K mcp <conn> call get_me '{}'
connector client $K disconnect <conn>
connector client $K check [--app github-mcp ...] [--json]
```

## connect

Starts the flow with `--callback` (default `http://127.0.0.1:18090/connected`)
as Macro's callback, prints the hosted page (opens it with `--open`) and
listens on the callback's port. The finished flow lands there with `session`
and a one-time `confirm` code; the command confirms it and prints the
connection. The service sends a flow only to its app origin, so boot it with
that origin: `local/run.sh --app-origin http://127.0.0.1:18090`.

Several flows at once (one callback origin, so one listener): start each
with `--no-listen`, serve `--callback` with anything that records the
landing's `session` and `confirm`, and finish each with `confirm`.

## check

Tod's live check on this service: per connection, MCP `initialize`,
`tools/list` and one read-only tool (`READ_TOOLS`), or one REST read through
the proxy (`REST_READS`; a unit test requires one per API definition).
`--json` prints the report Macro Connect's check printed (its
`docs/testing.md`, "The `--json` report"), plus each row's `connection`;
`refreshed` is always `null` (the service doesn't say). Exit status 1 on any
`fail`. Not yet: `--write` (a create-then-delete pair) and
`--tools-snapshots` drift.

## Forcing a refresh

The API has no refresh route: a call refreshes a token due within
`REFRESH_EARLY_SECS` (120), and the scheduler those due within
`REFRESH_HORIZON_SECS`. Locally, make one due, then call:

```sh
psql "$CONNECTOR_DATABASE_URL" -c "UPDATE connections SET expires_at = 0 WHERE id = '<conn>'"
connector client $K check --app <provider>
```
