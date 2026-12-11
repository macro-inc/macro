---
pr: 916
title: "fix(email): read Gmail's labels again when someone looks at them"
date: 2026-12-11
area: "email"
crates:
  - "email_core"
  - "email_types"
  - "email_service"
  - "email_e2e"
  - "web"
  - "sdk"
  - "agent_harness_service"
paths:
  - "apps/web/src/lib/queries/email/labels.test.ts"
  - "apps/web/src/lib/queries/email/labels.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/tests/email-e2e/ledger/manifest/network.ts"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/import_ports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/stored_catalog.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/admission.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/history.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/email/core/src/mailbox/label_catalog_look.rs"
  - "crates/email/email/core/src/mailbox/label_catalog_look/ports.rs"
  - "crates/email/email/core/src/mailbox/label_catalog_look/test.rs"
  - "crates/testing/email_e2e/AGENTS.md"
  - "crates/testing/email_e2e/coverage/checks.tsv"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/coverage/proofs.tsv"
  - "crates/testing/email_e2e/coverage/sources.toml"
  - "crates/testing/email_e2e/src/provider_catalog.rs"
  - "crates/testing/email_e2e/tests/state_labels.rs"
  - "crates/types/models/email_types/src/gmail/inbox_sync.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/sdk.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "postmortems/2026/2026-12-11-pr916-read-gmail-s-labels-again-when-someone-looks-at-them.md"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/email_service/src/api/context.rs"
  - "services/email_service/src/api/email/labels.rs"
  - "services/email_service/src/api/email/labels/refresh.rs"
  - "services/email_service/src/api/swagger.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_effects.rs"
  - "services/email_service/src/outbound/label_catalog_look.rs"
  - "services/email_service/src/util/redis/label_catalog.rs"
  - "services/email_service/src/util/redis/label_catalog/test.rs"
severity: user-facing
source: written
---
# fix(email): read Gmail's labels again when someone looks at them

[#916](https://github.com/macro-inc/macro-internal/pull/916), opened 2026-12-11.

## Symptom

A label renamed or added in Gmail itself within five minutes of Macro's last read of the inbox's labels kept its old name, or stayed missing, in Macro's label list, sidebar, Labels dialog and `label:` suggestions until new mail arrived in that inbox. In a quiet mailbox that could be days.

## Root cause

Gmail pushes a notification for a label created, renamed or deleted, though its history records no message change. But Macro read Gmail's label list only inside a push's inbox sync (`refresh_if_due`, once its five-minute window had passed), when a message named a label Macro lacked, or during an import. A change made within five minutes of the last read came with a push that read nothing, and a mailbox that got no more mail was never read again, however often someone looked at its labels. This first said Gmail sends no push for a label change, as the emulator then modelled; a dev walk on a real Gmail inbox showed it does, and the emulator now notifies too.

## Fix

- A label reader turning on in the web (Mail, the Labels dialog, `label:` suggestions, routine label pickers), or the tab coming back with one on, calls `POST /email/labels/refresh`, at most once per five minutes per tab and again after a failed call.
- The route reserves a look per Gmail inbox the caller owns or manages. It skips an inbox whose catalog was read within the window, and takes at most one look per inbox per window in Redis. It then queues a `label_catalog` inbox-sync operation.
- The worker runs the same `refresh_if_due` a push runs, so a look shares the push's claim, sync budget and unlisted-label memory.
- A Gmail catalog change is now announced to delegates as well as the owner, so a delegate who looks sees the result.

## How it was found

Code reading after the open-tabs fix for Gmail labels, confirmed in the Gmail emulator, which then sent no push for a rename. A dev walk on a real Gmail inbox later showed a change outside the window arriving within seconds, and one inside it waiting.

## Prevention

- An email e2e scenario renames a label in the Gmail emulator within the window of the last read: Gmail's notification and a look inside the window read nothing. A look after the window stores the new name and tells the open app, with exactly one more read of Gmail's labels; a second look within the new window reads nothing. It failed with the worker's dispatch emptied.
- Unit tests pin the look's reservation per inbox, that one failing inbox leaves the others asked, and the delegate announcement. Web tests pin that a reader turning on, or the tab coming back with one on, looks once per five minutes across readers, waits for a pending login, and asks again after a failure. The Redis reservation has its own tests against Redis.
- The new route and queue operation are in the e2e coverage ledger under F-019.

## Prior art

- [#888](https://github.com/macro-inc/macro-internal/pull/888): the `label_catalog_updated` event and the GraphQL-cache readers this change feeds; it fixed open tabs, but only once a push found the change.
- [#13731](https://github.com/macro-inc/macro/pull/13731): the stored catalog, its five-minute claim, and the count-based e2e proof this scenario copies.
- [#13756](https://github.com/macro-inc/macro/pull/13756): the memory of label ids Gmail no longer lists, which the look reuses through `refresh_if_due`.
- [#13748](https://github.com/macro-inc/macro/pull/13748): the inbox's Gmail sync budget, also shared rather than given a second one.
- [#899](https://github.com/macro-inc/macro-internal/pull/899): Outlook's catalog announcement to every viewer of the inbox; Gmail's now does the same.
- [#8712](https://github.com/macro-inc/macro/pull/8712): Calendar syncing once when it opens on an event it lacks, the precedent for a read triggered by looking.
