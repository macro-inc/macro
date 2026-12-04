---
pr: 8307
title: "fix(email): stop squishing the Macro logo in digest and invite emails"
date: 2026-10-19
area: "email"
crates:
  - "email_formatting"
  - "invite_email"
  - "ses_client"
paths:
  - "crates/email_formatting/README.md"
  - "crates/email_formatting/src/test.rs"
  - "crates/email_formatting/templates/digest.html"
  - "crates/invite_email/src/test.rs"
  - "crates/invite_email/templates/colleague_joined_macro.html"
  - "crates/invite_email/templates/invite.html"
  - "crates/invite_email/templates/invite_to_channel.html"
  - "crates/invite_email/templates/invite_to_team.html"
  - "crates/ses_client/src/invite_user/test.rs"
  - "crates/ses_client/templates/invite_user.html"
severity: user-facing
source: enriched
---

# fix(email): stop squishing the Macro logo in digest and invite emails

[#8307](https://github.com/macro-inc/macro/pull/8307), merged 2026-10-19.

## Symptom

The logo appeared horizontally squeezed in notification digests and invitations.

## Root cause

The templates forced a 174 by 116 image into a square 36 by 36 box.

## Fix

The digest and invitation templates in `email_formatting`, `invite_email`, and `ses_client` use a 54 by 36 image and widen its table cell. That preserves the original 3:2 aspect ratio.

## How it was found

A teammate reported the distorted logo in the digest email.

## Prevention

`crates/email_formatting/src/test.rs`, `crates/invite_email/src/test.rs`, and `crates/ses_client/src/invite_user/test.rs` cover the rendered logo proportions.

## Prior art

- [#6524](https://github.com/macro-inc/macro/pull/6524): Introduced the square rendering dimensions.
