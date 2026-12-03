# Contracts

Contracts is where a team prepares signing packets and tracks them to
completion. The `enable-contracts` feature flag controls the `/app/contracts`
route; without it `/app/contracts` redirects to Home. The public signing
page at `/app/sign#<secret>` is not behind the flag: whether a link opens
anything is the server's answer. The rail entry starts under **More** and can be moved onto
the rail from Customize sidebar.

Packets are stored on the server, per signed-in account, and Macro emails
recipients: an invitation with a signing link when it is a signer's turn,
reminders, and, once everyone has signed, a link to the completed packet for
every party. Replies to that mail go to the sender. The workspace follows the
server on its own: a signer's progress shows within about half a minute, or
at once when the window is focused again. A packet removed in another tab (a
deleted draft, a packet merged away) disappears when Contracts is reopened.

## Workspace

The inner sidebar lists four packet filters (All packets, In flight, Needs my
signature, Completed) and the databases: Customer Agreements, Vendor MSAs,
NDAs and Offer Letters to start, plus **New database**. A packet lives in one
or more databases and shows in each.

A database is a table with one row per packet: the Packet block (title and
document count), Packet status, Signers (one segment per signer and a count),
Company, Owner and Expires. Packet status is set by the system: Draft, Sent,
Partially Signed, Signed, Declined, Voided or Expired. A packet marked signed
outside Macro shows Signed with an **Offline** tag.

Press a Packet block to open the packet drawer beside the table. It shows the
status, quick actions, document thumbnails (press one to read the document
with signed fields filled in), each recipient's place and progress, the
databases the packet lives in, its expiry and reminder cadence, and the
activity log. Quick actions depend on status:

- Draft: **Place fields**, **Merge packet**, **Delete draft**.
- Sent or Partially Signed: **Resend reminder**, **Re-upload** (replace one
  document; signatures are cleared and signers get new links), **Audit
  certificate**, **Download PDF**, **Merge packet**, **Mark signed offline**,
  **Void**.
- Any sent packet: **Audit certificate**, **Download PDF**.

**Download PDF** saves the packet as one PDF named after it: every document
page as signed so far, with signatures, entered text and signing dates in
their fields, followed by the Certificate of Completion. Pages are flattened
to images.

**Merge packet** folds another open packet (a draft or one out for signature)
into this one, for a packet created by mistake instead of updating an existing
one. A dialog lists the packets that can be merged in. The chosen packet's
documents, recipients, fields and databases move into this packet; a document
with the same bytes and a recipient with the same email are kept once, and a
signer who joins signs before a sender who countersigns last. The merged
packet is removed: its signatures are discarded and its signing links stop
working, which the dialog warns about when that packet is out for signature.
Its history stays readable in this packet's drawer under **History of
“<title>”, merged in**, and the activity log records the merge. If this packet was already
out for signature, its signatures are cleared too and signers get new links.

Reminders follow the packet's cadence on their own: once the cadence has
passed since a pending signer was last contacted, they are emailed again and
the activity log records the reminder, whether or not the sender has
Contracts open. **Resend reminder** emails the signers whose turn it is now.

A signer whose turn it is shows **Copy signing link**; when that signer is the
viewer it shows **Sign now**. Both ask the server for a link at that moment:
a packet carries no link of its own, so nothing is copied or opened if the
request fails, and a notice says so. On the web **Sign now** opens the viewer's
link in a new tab, which appears empty for a moment while the link is
fetched. In the desktop app it opens the signing page in the app's own
window, in place of Contracts; go back to return. Copying a link for someone else adds "<sender> copied a signing link
for <signer>" to the activity log and the certificate, so a signature made
with it is not mistaken for one made from the signer's own mail. An email
that could not be delivered shows there too, as "An email to <recipient>
could not be delivered".

## New packet

**New** (sidebar or header) opens a three-step flow. Set up and Place fields
replace the list in the main pane; the header names the steps.

1. **Set up**: a page, not a dialog. The title is the large field at the top
   (the first document names an untitled packet). Documents go in the drop
   area, by dragging PDFs onto it, **Upload PDF**, or **Choose from Drive** to
   pick PDFs and Word documents already in Macro (a Word document is added as
   the PDF Drive made of it and shows "from DOCX"; other formats are refused
   by name); once there is one, the area shrinks to a row under the list.
   Recipients have a name, an email and a role (Needs to sign, Receives a
   copy). The viewer starts as the last signer, a row marked **You** with its
   own remove button; **Add myself as a signer** brings them back. With two
   or more signers, **Sign in order** / **All at once** chooses whether each
   is invited after the one before has signed. Database, Company, Expires and
   Reminders sit in the Settings column on the right (below the form in a
   narrow pane), with what is still missing written under them. A PDF dropped
   anywhere on the page is added. **Place fields** creates the draft; while
   something is missing, or a document is still uploading, it says so beside
   the button instead. Nothing on the page can be changed while the draft is
   being created. **Cancel** returns to the list and discards the documents
   uploaded for it. Phones do not create packets.
2. **Place fields**: choose who fields are for on the left, then drag a field
   (Signature, Initials, Date Signed, Full Name, Email, Text Input, Checkbox)
   onto a page, or press it to drop it on the current page. Drag a placed
   field to move it and its corner to resize it (it stops at the page edge);
   arrow keys nudge, Shift with an arrow key resizes, and Delete removes.
   Placement is saved when the step is
   left, including by the sidebar. The panel on the right reassigns the selected field, toggles
   Required, and lists what still blocks sending: every signer needs at least
   one signature field. A signer with no signature field in one document is a
   warning, not a block.
3. **Review and send**: a card with the documents, signers, databases and
   field counts. **Send to <first signer>** sends the packet, emails the
   signers whose turn it is, and opens its drawer.

**Upload PDF** takes PDFs only, up to 25 MB each; a larger file is refused
by name before anything is uploaded, and a `.docx` from disk is refused.
Put a Word document in Drive first and choose it from there.

A workspace lists a sender's 2,000 most recent packets; with more than that,
a line above the table says older ones aren't listed.

## Signing page

`/app/sign#<secret>` needs no account; the link's secret is the part after
`#`, which the browser keeps to itself. It lists the packet's documents with the
fields left in each, shows progress in the header, and **Next field** scrolls
to the next required field. **Sign here** opens Adopt your signature (Draw,
Type in one of three faces, or Upload a PNG or JPEG image); on a phone it is
a bottom
sheet. Text fields are typed in place; the date, name and email are filled in
at signing. The header counts required fields only. **Finish** enables once
every required field is done and every document has opened; a document that
fails to load offers **Try again**. Finishing records consent to sign
electronically, then the signature. **Other
actions → Decline to sign** declines and closes every link. A link that was
used, replaced, voided or expired, or whose turn has not come, shows "This
signing link isn't active". When the server cannot be reached the page keeps
trying for a short while on "Loading document…", then shows "This page
couldn't load" with **Try again**. If the connection drops while finishing
and the link then stops working, the page says "Your signature may already
be recorded" and points to the email with the completed copy, since a link
stops working once it has signed.

The link each party is emailed when a packet completes opens the same page
in a read-only state: the packet's title and completion date, every document
with its signed fields filled in (tabs switch documents), **Certificate of
Completion**, which opens the certificate in a dialog (a sheet on a phone),
and **Download PDF**. There is nothing to sign, finish or decline.

## Certificate

**Audit certificate** shows the Certificate of Completion: envelope id, sender,
created and completed times in UTC, routing, each signer's email, link id,
user agent, disclosure and signing times and signature, the SHA-256 state
digest before signing and after each signature, and the event log
(`contract.created`, `contract.sent`, `contract.viewed`,
`contract.signed_by_recipient`, `contract.completed`, and the audit entries).
Each signer's IP address is the one the server saw them sign from; it reads
"Not recorded" when there was none. A line above the page says whether the
stored log still matches its hash chain ("Audit log verified"); the server
checks it, and the line is absent when the check could not be made. After a
document is replaced, only the digests from the replacement on are listed.

## Driving it without a backend

`apps/web/src/features/contracts/browser-test/workspace.html` mounts the real
workspace over a browser-local stand-in for the server (localStorage and
IndexedDB; no email is sent and links open only in that browser profile); add
`?seed=demo&now=2026-11-12T18:00:00.000Z` for a database with a packet in
every status. `signing.html#<token>` is the signing page (add `?now=` before the `#` to pin
its clock too). The viewer in
the fixture is a signer named Avery Lee; **Copy signing link** writes the link
to `document.body.dataset.copied` and **Sign now** writes it to
`document.body.dataset.opened`. A party's link to a completed packet there is
`signing.html#completed.<packet id>.<recipient id>`.
