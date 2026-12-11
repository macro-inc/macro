# Agent permissions: deploy smoke check

Before services deploy, migration `20261209232022` adds the policy tables'
foreign keys to `"User"` and `agent_session` `NOT VALID` under a 2 s
`lock_timeout`: behind a long transaction on either table it times out,
rolls back, and the migrate job fails before any service deploys; rerun
the migrate job.

After a deploy that changes `split_by_flag` or DSS's layering, against the
deployed DSS (flag off for the caller unless said):

1. CORS preflight: `curl -si -X OPTIONS -H 'Origin: <app origin>'
   -H 'Access-Control-Request-Method: PUT' -H 'Access-Control-Request-Headers:
   authorization,content-type' <dss>/documents/<id>` answers 200 with
   `access-control-allow-origin: <app origin>`.
2. Upgrade route: the app's sync websocket (`<dss>/sync/ws`, `wss://`)
   connects (101) and the document editor syncs.
3. Swagger: `<dss>/docs/` and `<dss>/api-doc/openapi.json` answer 200.
4. 404: `curl -si <dss>/no/such/path` and `<dss>/agent-permissions/catalog`
   (signed in, flag off) answer a bare 404 with an empty body, as before.
5. SDK read: a code-mode program or the SDK reads a document
   (`macro.documents.byId(<id>).content()`).
6. Flag on for one test person: `GET <dss>/agent-permissions/catalog` with
   their token answers 200.
7. Policy-route preflight: the step 1 `OPTIONS` to
   `<dss>/agent-permissions/catalog` answers 200 with
   `access-control-allow-origin: <app origin>`, whatever the flag. A 404
   there makes the browser refuse every policy call ("Couldn't load these
   permissions.").

The route-by-route proof is `document_storage_service`'s
`api::split_by_flag_test`.
