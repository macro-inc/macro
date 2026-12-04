---
pr: 10358
title: "fix(email): import Gmail signature images pasted from messages"
date: 2026-11-11
area: "email"
crates:
  - "email_service"
paths:
  - "docs/agent-guide/settings.md"
  - "services/email_service/src/api/email/settings/import_signature.rs"
  - "services/email_service/src/api/email/settings/import_signature/gmail_images.rs"
  - "services/email_service/src/api/email/settings/import_signature/gmail_images/test.rs"
  - "services/email_service/src/api/email/settings/patch.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): import Gmail signature images pasted from messages

[#10358](https://github.com/macro-inc/macro/pull/10358), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Importing a Gmail signature failed with "Couldn't import images from your Gmail signature" whenever the signature held images pasted into Gmail's signature editor from an email. Gmail keeps those images as Gmail web URLs (path `/mail/u/<n>`, with `view=fimg`, `disp=emb` and `realattid` parameters), which load only in that mailbox's signed-in browser session. Import rehosts every signature image onto SFS with an unauthenticated GET, so these always came back unresolved and the whole import was refused with a 422.

A second bug sat behind it. `extract_all_image_urls` (scraper) returns attribute values with entities decoded, while `rewrite_html_image_links` (lol_html) sees them raw, and sanitized HTML always writes `&` as `&amp;`. So any signature image whose URL has a query string was uploaded to SFS but never swapped into the saved HTML, and kept pointing at its original host. Every Gmail-embedded URL has a query string, so fixing the fetch alone would still have saved broken images.

## Fix

```
import_signature_handler
  └─ rehost_html_images(html, &GmailSignatureImages::new(email_api, link_id))
       each  URL not already on SFS (fetched concurrently):
         Gmail web image URL ──(one Gmail read at a time)──┐
           permmsgid=msg-f:<n>  → messages.get(hex(<n>))   │ cached per message
           else th=<id>         → threads.get(<id>)        │ for the import
                                  (404 → messages.get(<id>))┘
           → the part whose Content-ID is realattid → attachments.get → bytes
         any other URL → public GET (unchanged)
       upload to SFS, rewrite src/srcset (entity-decoded match)
  unresolved > 0:
    a Gmail read hit a rate limit / transient error → 502 ("try again")
    otherwise                                       → 422 (re-add the image)
```

`permmsgid=msg-f:<decimal>` is the message's Gmail id, which the API spells in hex. Images from messages the mailbox sent carry a `msg-a:` id instead, so their URL names only the thread in `th`; older URLs put the message id there. `realattid` is the inline image's Content-ID. Reads go through the rate-gated `ctx.email_api` like sync's, against the importing inbox's own mailbox (`users/me` with that link's token).

Gmail reads are serialized on purpose: a new inbox's backfill can hold all but two of the mailbox's live request slots, and firing one read per image at once got the extra ones refused by the gate. Those refusals (and transient Gmail errors) now answer 502, which the settings page shows as "Failed to import signature. Please try again.", instead of telling the user to re-add images that exist.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
