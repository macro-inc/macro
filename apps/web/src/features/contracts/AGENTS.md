# Contracts

## What it is

The Contracts module: databases of signing packets, the packet drawer, the
new-packet flow (set up, place fields, review and send), the public signing
page, and the Certificate of Completion. `enable-contracts` gates the sender's
workspace. The signing page has no gate: a recipient is nobody the app
knows, and the server decides what a link opens.

## How it works

Packets live on the server: `crates/contracts`, behind the document storage
service's `/contracts` routes, which also mails recipients their invitation,
reminders and a link to the completed packet. Two adapters implement the
contracts in `context/` over those routes: `queries/server-contracts.ts` is
`ContractsContext` for the workspace, `queries/server-signing.ts` is
`SigningContext` for a signing link, and `queries/server-shared.ts` holds
what both use (reading answers and refusals, the opened-PDF cache). The transport is `lib/service-clients/service-storage/contracts.ts`
(`storageServiceClient.contracts` for the sender, `.contractSigning` for the
holder of a link); `queries/app-contracts.ts` gives the adapter the real
client and the app's query client. Nothing above `queries/` knows where
packets are stored.

The workspace is one TanStack query. As it opens it reads the databases and
every packet, page after page (at most 40 pages); from then on it asks the
change feed (`/contracts/packets/changes?since=<asOf>`) every 30 seconds and
when the window is focused, and puts the changed packets in place by id. A
change made here writes the packet the server answers with into the query
and reads nothing again. The workspace mounts once per confirmed sign-in
(`PerSignIn` over `useQueryAccount`) and closes while a new login is being
confirmed.

`queries/local-contracts.ts` is the backend-free test double: it runs the
lifecycle in `core/` against localStorage (packets) and IndexedDB (PDF bytes)
behind the same two contracts. Unit tests and the browser fixture run the
real views over it. `core/lifecycle.ts` mirrors
`crates/contracts/src/domain/lifecycle.rs`; change them together, or the
fixture stops showing what production does.

## Start here

- `core/lifecycle.ts`: every packet transition (send, view, sign, decline,
  void, expire, replace a document, mark signed offline) as a pure function.
- `core/status.ts`: the packet status. It is derived, never stored.
- `core/audit.ts`: the event hash chain and the packet state digest.
- `queries/executed-pdf.ts`: the downloadable PDF, drawn page by page on a
  canvas (documents with their printed fields, then the certificate) and
  written with `block-pptx/core/pdf`. It receives the certificate as words
  (`components/certificate-sheet.ts`), so it knows no language.
- `context/contracts-context.tsx`: what the views need from a host.
- `queries/server-contracts.ts` and `queries/server-signing.ts`: the
  production adapters, and `queries/packet-schema.ts`, the zod shapes every
  response is read with.
- `contracts.tsx` / `signing.tsx`: production wiring for `/contracts` and
  `/sign#<secret>`.
- `drive-document-source.tsx`: the app's Choose from Drive control, passed
  to the workspace as its `documentSource`. It is the only file here that
  reaches Drive; the fixture passes a stand-in.

## Scope

- Owns: packets, their fields and events, placement, signing, the certificate.
- Not here: PDF viewing and markup for Drive documents → `features/block-pdf`;
  the shared database editor → `features/database`.

## Recipes

- Add a packet transition: the server first (`crates/contracts/AGENTS.md`),
  then `service-storage/contracts.ts` with the regenerated types →
  `context/contracts-context.tsx` → `queries/server-contracts.ts` or
  `queries/server-signing.ts` (+ test over the fake clients in
  `tests/server-store.ts`) → `core/lifecycle.ts`
  (+ test) and `queries/local-contracts.ts` for the test double → the view.
- Add a field kind: `core/packet.ts` `FIELD_KINDS` → `core/fields.ts` →
  `components/field-kind.tsx` → `components/signing-field.tsx` →
  `queries/packet-schema.ts`.
- Add user-visible text: `lib/i18n/locales/en/contracts.ts`.

- Add a packet operation to an adapter: wrap it in `traced`
  (`queries/traced.ts`) with a static `contracts.<area>.<verb>` name, the
  same in both adapters, and ids or counts only.
- Tell the user why a change was refused: `views/shared/failure-text.ts`.

## Checks

- `bun run test src/features/contracts`
- `bun run test src/lib/service-clients/service-storage/contracts.test.ts`
  for the transport: the signing header, upload parameters, refusals.
- `bunx playwright test --config src/features/contracts/browser-test/playwright.config.ts`
  drives the real views over the local adapter: a packet from upload to
  certificate across two tabs, every status in a seeded database, signing on
  a phone, and a party reading a completed packet.
  `workspace.html?seed=demo&now=<ISO time>` shows the seeded workspace. No
  browser test reaches the server; exercise the server adapter against a
  local stack.

## Gotchas

- `tests/server-wire.json` is what the signing engine really sends, written
  by `crates/contracts` from its own responses. Never edit it by hand: change
  the server, renew it (`cargo test -p contracts renew_the_web_apps_copy --
  --ignored`), and make `queries/server-wire.test.ts` pass by fixing
  `queries/packet-schema.ts`.
- A PDF page is white in every theme. Text and marks drawn on it use fixed
  colors or `--tone-print`, never theme tokens such as `text-ink`.
- Field text sizes are `cqw` of the page (`PdfPage` is the container), so a
  field keeps its proportions at any page width. Do not make a field wrapper a
  size container; `SignatureMark` carries its own.
- A list (the workspace's pages and the change feed) leaves drawn and
  uploaded signature images out: the mark arrives with an empty `dataUrl`.
  Call `loadPacket` when a packet is opened and before anything draws its
  signatures (the document reader, the certificate, the PDF); the adapter
  keeps the whole packet, so `packets()` carries the images from then on,
  and reads a packet held whole again when a change brings a new signature.
- A signing link is made on request (`signingLink`): the server keeps only a
  hash of each secret, so a packet never carries one. `access` says whose
  turn it is; `access.token` exists only in the local adapter. Every call
  mints a new secret, and the earlier ones keep working.
- A signing link is `/app/sign#<secret>`: the secret is the address's
  fragment, which a browser never sends to a server. Signing links are
  redacted from analytics, and the signing page sends no analytics events.
  The secret is still in the window's address and its history, so do not
  claim it is stored or logged nowhere. Never build a link with the secret
  in a path or a query, the fixture's included.
- The desktop and mobile apps route by fragment, so there the address is
  `#/sign#<secret>`: the secret is what follows the last `#`
  (`linkSecretOf`). The routed page takes the fragment from the router's
  location (`routes/pages.tsx`), not the window: during the in-app
  navigation that Sign now makes in the desktop app, the window still shows
  the page before, and the router changes it without a `hashchange`.
  `createLinkSecret` reads the window and is for the fixture, which has no
  router.
- Sign now and Copy signing link ask the server for the link, but a browser
  lets only the press itself open a window or write to the clipboard, and
  Safari stops counting a press that waited on the network. The host
  capabilities `openWhenReady` and `copyWhenReady` (`link-handoff.ts`) are
  therefore called inside the press with the link still a promise. Never
  await before calling them.
- A link's secret goes to the server in the `x-macro-signing-link` header
  and nowhere else: not a request URL, a query key, a span, or a log line.
  The signing session's query is keyed by a random page id.
- The signing session is asked for a few more times when it fails (four
  after a lost connection, two after a failing answer), then becomes
  `failed`, which the page shows with Try again (`reload`). A refused link
  is an answer, never retried. A link that dies right after a sign attempt
  that got no answer becomes `possibly_signed`: the signature probably went
  through, and the page says so instead of calling the link inactive.
- The workspace reads at most 40 pages as it opens. When there are more,
  `packetsCapped` is true, the views say only the most recent packets are
  shown, and `contracts.workspace.capped` is noted (`noted` in
  `queries/traced.ts`).
- A whole read of a packet (`loadPacket`, or the re-read after a link is
  taken for another signer) never replaces a held packet that has more
  log entries: that one came from a change made while the read was on its
  way.
- Opened PDFs are kept eight at a time per adapter; opening another closes
  the one used longest ago (`release`). A view's `PdfDocument` is a handle
  that opens its document again on its next use, so never hold the opened
  document itself.
- A PDF is a file with `%PDF-` in its first kilobyte (`queries/pdf-bytes.ts`),
  as the server reads it, and at most `MAX_DOCUMENT_BYTES`; a larger one is
  refused before it is uploaded.
- An uploaded document's name travels in the `x-macro-document-name` header,
  percent-encoded, not in the query: a name can say what the document is.
- The server decides `isSender` (the recipient whose address is the
  sender's own) and ignores what a draft says; read it from the packet that
  comes back. The local adapter does the same in `createDraft`.
- A link the sender takes for another signer is recorded
  (`audit.link_issued`); their own is not. Mail that bounced is recorded as
  `audit.mail_undelivered`. A log entry of a kind this version does not know
  is left out when a response is read (`wireEvents`), so add a new kind to
  `PACKET_EVENT_TYPES` and `components/activity.ts` to show it.
- A drawn or uploaded mark must be a PNG or JPEG data URL (`isMarkImage`);
  the server refuses anything else as `invalid`.
- The change feed does not report a packet removed elsewhere (a merge or a
  deleted draft in another tab). The workspace reads everything once each
  time it mounts; do not rely on a refresh to drop a packet.
- A change writes into the workspace query only after stopping a refresh in
  flight (`write` in `queries/server-contracts.ts`), which would otherwise
  put the older packet back. The query reconciles by id, so views get store
  proxies: read them, never clone or keep one as a snapshot.
- A refused request is JSON `{ code, message, fieldIds? }`.
  `toContractsError` (`queries/server-shared.ts`) maps every
  `ContractsErrorCode` to the feature's error
  kinds; a code it lists nowhere fails to compile there.
- A party's link to a completed packet opens the `completed` session: the
  documents, the certificate and the PDF, and no signing. The local adapter
  derives that link from the packet (`localCompletionToken`); the server
  mails a secret.
- Local adapter: another tab can receive a change notice before its copy of
  localStorage has caught up. `queries/change-feed.ts` follows the `storage`
  event as well; keep both.
- Local adapter: every write goes through `mutate` in
  `queries/local-contracts.ts`: it reads
  storage, changes, and stores inside one cross-tab lock
  (`queries/exclusive.ts`), redoes the change if storage moved before it
  could be stored (the only protection in a browser without Web Locks),
  reports a write the browser refuses, and never replaces a snapshot it cannot
  read. Do not write the snapshot any other way.
- Paints of one PDF run one at a time (`queries/pdf-document.ts`), and a
  paint whose page scrolled away is skipped. Pass `renderPage` a real
  `wanted` check; `PdfPage` releases its bitmap when a paint fails.
- What a signed field prints lives in `core/printed-fields.ts`, and the
  signature faces in `core/signature-style.ts`. The page and the PDF both
  read them; change printing there, not in one renderer.
- Merging keeps the source's log whole under `merged`, never spliced into
  the target's chain: each event's hash depends on the one before it. The
  entry carries the source's recipient names, because its events refer to
  recipients the merged packet may no longer have.
- A merge into a packet out for signature clears signatures like a replaced
  document does, so `core/certificate.ts` lists state digests only from the
  last `audit.documents_replaced` or `audit.packets_merged` on.
- A `DocumentSource` hands over files one at a time and waits for each
  (`onFile` returns a promise); the new-packet page refuses Place fields,
  and says why, until every hand-over has settled.
- The new-packet page (`views/new-packet-page.tsx`) replaces the list in the
  workspace's main pane, like `PlaceFields`. Leaving it any way but creating
  the draft discards the documents uploaded for it; a draft whose create was
  still on its way when the page closed stays in the list.
- The local store's clock records expiry and due reminders (`onSchedule`). A
  transition that returns its packet unchanged writes nothing, so the clock
  is free when nothing is due. On the server a worker does this, whether or
  not anyone has Contracts open.
- The audit chain shows consistency of the entries present, nothing more:
  whoever holds the log could rewrite it. Do not word UI or docs as if it
  proved authenticity or completeness. In production the server checks it
  (`verifyLog` asks `audit-check`); a check that could not be made says
  nothing, and the dialog then shows no verdict.
- A placement store holds Solid proxies. Save `placement.snapshot()`, never
  the proxies: they cannot be cloned or compared across writes.
- Iterate packets and fields with `Key` on their id, not `For`: every store
  write replaces the objects, and `For` would remount the row or the field
  being typed in.
- Replacing a document clears every signature and issues new links
  (`replaceDocument`); a used, voided, or expired link opens nothing.
- Ids the views make (recipients, fields) are stored by the server and must
  be UUIDs: `uuid` v7.
- A DOCX chosen from Drive is taken as the PDF Drive converted it to
  (`queries/drive-file.ts`) and marked `convertedFrom: 'docx'`. A `.docx`
  uploaded from disk is refused: nothing here converts one.
- Key mounted views on a packet's id, not the packet object: every store
  write replaces the objects, and a view keyed on one remounts. `PlaceFields`
  must be keyed that way; its placement belongs to one packet.
- A signer's consent is its own step (`acceptDisclosure`); `signPacket`
  refuses without it. Signing also needs every document to have opened.

## Related

- Rules: `.agents/rules/web/architecture.md`, `.agents/rules/web/mobile.md` ·
  Docs: `docs/agent-guide/contracts.md`
