---
pr: 7608
title: "fix(channels): grant channels comment access to shared PDFs"
date: 2026-10-06
area: "channels"
crates:
  - "channels"
  - "integration_tests"
  - "local_e2e"
  - "web"
paths:
  - ".sqlx/query-1ac95ce3231ecad2ab682a8c026c7c46856c031226d176cb9078869e66b394fa.json"
  - ".sqlx/query-200c23797d6058b842c1b2e3756c8ec605652b8a249332583fcf1494ea7bf2b3.json"
  - "Cargo.lock"
  - "apps/web/src/lib/core/component/ForwardToChannel.test.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "crates/channels/Cargo.toml"
  - "crates/channels/fixtures/reference_share_documents.sql"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/channels/src/domain/reference_sharing/test.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions/test.rs"
  - "crates/integration_tests/local_e2e/tests/channel_mutations.rs"
severity: user-facing
source: backfilled
---

# fix(channels): grant channels comment access to shared PDFs

[#7608](https://github.com/macro-inc/macro/pull/7608), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sharing a PDF in a channel message granted the channel `view` access, so members could not comment on it. A PDF reference now grants the channel `comment` access.

- **Backend (`crates/channels`)**: the domain policy `grant_level` takes the referenced document's file type. PDFs grant `comment`, capped at the sharer's own access, so a viewer still passes on only `view`. Other references keep their current levels. The Postgres adapter looks up `Document."fileType"` for document references and reuses the existing cached query. If the channel already has a grant on the PDF, the reference leaves it unchanged, as before.
- **Frontend (`ForwardToChannel`)**: the share modal's "send to channel" flow re-applies the selected level after sending. It defaulted non-markdown items to `view`, which would have downgraded the new grant, so PDFs now default to `comment`.
- **Local e2e**: `channel_mutations` attaches the seeded "Project Roadmap" document, which is a PDF, so its assertion now expects `comment`.
- **Agent guide**: `documents.md` describes the new behavior and how to verify it.

Existing channel grants on PDFs are not backfilled. Owners can still change the level in the share modal. Converted DOCX files are not treated as PDFs here.

## How it was found

_not recorded_

## Prevention

- `cargo test -p channels --all-features`: 281 passed. New domain tests cover PDF levels by sharer access and non-PDF file types. New Postgres tests cover PDF → `comment`, the viewer cap, a non-PDF document → `view`, and keeping an existing grant.
- `bun run test` for `ForwardToChannel.test.tsx` (16 passed, including the new PDF default) and `ShareButton.test.tsx` (45 passed).
- `just check`, plus offline clippy for `channels`.
- End-to-end on the local Cloud stack with this branch's binaries. Alice attached `pdf.pdf` in a private channel with Bob. Bob opened it, saw the `Comment` tool (it only renders when `canComment` is true), and posted a comment that persisted. The DB shows `ChannelSharePermission` and `entity_access` at `comment` for that PDF and channel. Alice's Share dialog lists the channel at `Comment` and defaults new shares to `Comment`.
- The ignored local e2e test (`local_e2e_integration_tests`) compiles but was not run. It needs the local-e2e stack and workers.

[pdf_channel_share_grants_comment.mp4](https://cursor.com/agents/bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpdf_channel_share_grants_comment.mp4)

[Bob sees Alice](https://cursor.com/agents/bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2F02_bob_sees_pdf_in_channel.png)
[Bob commented on the PDF](https://cursor.com/agents/bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2F03_bob_commented_on_pdf.png)
[Alice](https://cursor.com/agents/bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2F05_alice_share_dialog_channel_comment.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2d0b351b-a5c6-4449-9392-a1c0625a8f06&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
