---
pr: 11453
title: "fix(auth): release the Google identity a refused Gmail connect linked"
date: 2026-11-19
area: "auth"
crates:
  - "authentication_service"
  - "email_service"
  - "macro_db_client"
  - "user_link_cleanup_handler"
paths:
  - ".sqlx/query-09c4ed2d01f4927c9acccfa3a9440c4e9ad01a639af9bb7f0d04b10d4af726a1.json"
  - ".sqlx/query-2c64392652498b5d105bc4e33aa7e9aa0743d151d908ac0dee0a714f6ec62f43.json"
  - ".sqlx/query-3d3ef801ec84913f876f93c0a514d7359f1c30588b553447fe1c6942ef7a9aa4.json"
  - ".sqlx/query-55e48af0ad851f509e8941e8cd4a1e1e7dd641a781342dbe9a1036b71f10dd72.json"
  - ".sqlx/query-a8a1181a9be888d5918572377117d36de736dd79784a54f4a9870b3e7575dc66.json"
  - ".sqlx/query-b95abaa6170b1dddfc84415f18cc427b7b90e6ae80ed351bec9de9a64538b7ad.json"
  - ".sqlx/query-be960f30dc2f0cf4420679420265f803996ee7e00277b60f96d6c7e5994275ee.json"
  - ".sqlx/query-e6fecd74eb164b652a0e2fcd1f097d5a734b4fe55fc3395fc55c23e7030a6db7.json"
  - "crates/macro_db_client/migrations/20261119053512_in_progress_user_link_identity_release.sql"
  - "crates/macro_db_client/src/in_progress_user_link.rs"
  - "crates/macro_db_client/src/in_progress_user_link/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
  - "services/authentication_service/src/api/oauth2/google.rs"
  - "services/authentication_service/src/domain.rs"
  - "services/authentication_service/src/domain/google_identity_links.rs"
  - "services/authentication_service/src/domain/google_identity_links/test.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/google_identity_links.rs"
  - "services/authentication_service/src/outbound/google_identity_links/test.rs"
  - "services/authentication_service/src/server.rs"
  - "services/email_service/src/outbound/inbox_connection/links.rs"
  - "services/user_link_cleanup_handler/README.md"
severity: user-facing
source: backfilled
---

# fix(auth): release the Google identity a refused Gmail connect linked

[#11453](https://github.com/macro-inc/macro/pull/11453), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A Gmail connect for a mailbox that has no Macro account of its own links the
mailbox's Google identity to the connecting account in FusionAuth (the link is
also that mailbox's Google sign-in, and FusionAuth binds an identity to one
user). When `/email/init` then refused the attempt (the inbox is still being
removed, the person declined to share it, payment required) or the attempt
lapsed unused, the link stayed on that account. Every other account that later
connected the same mailbox hit FusionAuth's `alreadyLinked`, the grant was
skipped, and the connect failed with `NO_GMAIL_GRANT` ("Gmail access was not
granted").

## Fix

```
Google callback: link_user creates the link on the requester  -> attempt.identity_link_created = true
/email/init refuses the attempt                                -> attempt.refused_at = now() (kept, not deleted)
attempt lapses unused (24 h)                                   -> due as well; the day-old cleanup skips it
auth service, every 5 min, per due attempt (<= 100):
  address has an account of its own, or the requester holds the inbox -> drop the attempt, keep the link
  requester has another attempt for the address past its callback,
    neither refused nor lapsed (a retry)                              -> leave it due (deferred)
  otherwise                                                           -> remove the link, then drop the attempt
  removal fails                                                       -> attempt stays due for the next round
```

Only a link this attempt created is ever released: `link_user` answering
"already linked" (an earlier sign-in or connect) records nothing, and so does a
link placed on the address's own account. If the callback creates the link but
cannot record it on the attempt, it unlinks exactly that identity before
answering the error, so no created link goes unrecorded.

The "still being removed" notice asks people to retry in a few minutes. A retry
of the same mailbox finds the link the refused attempt created, so it records
none of its own; releasing the link between that retry's callback and its
`/email/init` would pull the identity out from under it. So while the requester
has another attempt for the address under way, the refused attempt waits. Any
other attempt counts, not only a newer one, since whichever callback ran first
created the link. When the retry connects, the inbox keeps the link; when it is
refused or lapses, the release goes ahead. The round reads the retry before the
inbox: a connect commits its inbox before it drops its attempt, so a retry that
connects between the two reads is seen as its inbox. A retry whose callback lands within
the moment between a round's check and its unlink can still fail once with
"Gmail access was not granted"; nothing stays linked, and the next try links
afresh. If that retry's `/email/init` also commits within the same moment, the
inbox connects without its Google link and asks to be reconnected. Closing that
fully would mean coordinating the release with the email service's connect
path, which this PR leaves out for a window that narrow. The release runs in the auth service
because it owns FusionAuth, as the Microsoft expired-grant cleanup does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
