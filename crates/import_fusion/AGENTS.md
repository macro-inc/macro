# import_fusion

## What it is

Read-only Autodesk Fusion inventory (hubs, projects, folders and each file's
latest version) and the download of one version's bytes, read through
Autodesk Platform Services (APS) Data Management v2 and OSS on the user's
`autodesk` connection. Used by the reviewed workspace importer in
`crates/import`.

## Start here

- `src/domain.rs`: the inventory, `FusionError`, `ApiBase` (where requests
  go), `SignedUrl`, the pure `download_parts`, and the ports
  `FusionConnections`, `SignedDownload` and `ConnectionCheck`.
- `src/outbound/client.rs`: `FusionApi` (the `FusionConnections` adapter),
  `FusionRead` (the closed set of requests), the tree walk, the download and
  the error mapping.
- `src/outbound/client/wire.rs`: the JSON:API answer shapes, each citing its
  reference page, and the pure decisions over them (tip version, file type,
  hidden entries, page and next-link checks). `client/fixtures/` holds
  answers built from Autodesk's documented shapes, not recordings
  (`fixtures/README.md`).
- `src/outbound/signed.rs`: `HttpSignedDownload`, the credential-free fetch
  of a signed URL.

## Boundaries

Reads only, through `connectors::ApiConnectionsService` (Macro Connect's
`autodesk` app) and the shared paced, retried transport in
`import_tracker::outbound::connection`, like `import_attio`. Only the signed
download URLs are fetched directly, with no credentials. Planning,
authorization, approval and writes to Macro belong to `import`; credentials
belong to `connectors` and Connect.

## Checks

- `cargo test -p import_fusion`
- `cargo clippy -p import_fusion --all-targets -- -D warnings`

## Gotchas

- Never accept request paths from callers: every URL comes from `FusionRead`
  on the `ApiBase` (Autodesk's API unless a host overrides it for a local
  vendor mock), built with `ApiBase::endpoint`, which percent-encodes each id
  as one path segment. Folder and version ids are URNs holding `:` and `?`;
  an OSS object key may hold `/` and is still one segment.
- Reads: `GET /project/v1/hubs`, `GET /project/v1/hubs/{hub}/projects`
  (paged by `links.next`), `.../projects/{project}/topFolders`, and
  `GET /data/v1/projects/{project}/folders/{folder}/contents?page[number]=N&page[limit]=50`
  (paged by page number while `links.next` is present), recursing into
  subfolders. A project's root folder (`relationships.rootFolder`) is the
  project itself: a Fusion Team project lists it, named like the project, as
  its one top folder, so it adds no folder and what is in it sits in the
  project (`wire::top_node`). Downloads: `GET /oss/v2/buckets/{bucket}/objects/{object}/signeds3download?minutesExpiration=10`.
- A projects `links.next` is resolved against the base and followed only if
  it keeps the base's origin and names a projects listing; a link already
  followed fails the read. A contents page whose entries all came on earlier
  pages, an empty page that links on, and a folder listed twice in a tree
  (a loop) fail the read as `Decode` instead of paging forever.
- A file is its item's tip (`relationships.tip`), found in the page's
  `included`; an item whose tip is missing is skipped with a warning. Its
  type is `fileType`, else the object key's extension, else `f3d` for a
  Fusion design (`versions:autodesk.fusion360:Design`), else the name's
  extension. Hidden items and folders are skipped. Warnings and span fields
  carry ids and counts only, never names.
- Fixtures are documented shapes with synthetic ids and names, not
  recordings: a real answer may differ (whether a Fusion design's version
  carries `fileType` and `storageSize` is unconfirmed). Never paste a real
  answer into them.
- The signed URL is a bearer secret: never log or record it (`SignedUrl`
  redacts `Debug`; reqwest errors are dropped because they carry the URL).
  `SignedUrl` decides what may be fetched: `https` anywhere, plain `http`
  only on the base's exact origin. `HttpSignedDownload` sends no
  `Authorization`, follows no redirect (a 3xx is `Upstream`), and has a
  total and a connect timeout.
- Downloads are capped at `MAX_DOWNLOAD_BYTES`: a version whose size says
  more, an answer whose size or chunk ranges say more, a part longer than
  what earlier parts left, and a streamed body past the cap are all
  `TooLarge`, the first two before anything is fetched.
- Rate limits: APS limits Data Management and OSS reads per endpoint per
  minute
  (<https://aps.autodesk.com/en/docs/data/v2/developers_guide/rate-limiting/>).
  Requests on one user's connection are spaced 250 ms apart; a 429 is
  retried after its `Retry-After` (held at most a minute), and one that
  outlasts the retries is `RateLimited`, a server error that does is
  `Unavailable`. 401 is `NeedsReauth`, 403 `Forbidden`, 404 `NotFound`.
- Macro Connect's handles name no vendor credential, so an account switch
  through Connect cannot be noticed: the check before staging
  (`Read::connection`) only confirms the user's `autodesk` connection still
  resolves (`NotConnected` when it is gone or turned off). Unlike
  `import_attio`, such connections are not refused.

## Related

- Rules: `.agents/rules/observability.md` · Crates: `crates/import_attio`,
  `crates/import_tracker`, `crates/connectors`
