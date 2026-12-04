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
source: backfilled
---

# fix(email): stop squishing the Macro logo in digest and invite emails

[#8307](https://github.com/macro-inc/macro/pull/8307), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Teo reported that the Macro logo in the notification digest email has the wrong proportions. The orange logo PNG these emails load (`static-file-service.macro.com/file/b911aba9-…`) is 174 × 116, a 3:2 ratio. Since #6524 the templates have forced it into a 36 × 36 box, so mail clients squeeze the mark horizontally.

[Digest logo before and after](https://cursor.com/agents/bc-21231c1d-cb66-479b-a1b5-b84b60907401/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdigest-logo-before-after.png)

## Fix

- Display the logo at 54 × 36 (and widen its `<td>` to 54) in every template that uses this PNG: `crates/email_formatting/templates/digest.html`, `crates/invite_email/templates/{invite,invite_to_channel,invite_to_team,colleague_joined_macro}.html`, and `crates/ses_client/templates/invite_user.html`.
- Authentication and FusionAuth emails are unchanged: they use the square 192 × 192 `macro-email-logo.png`, which 36 × 36 displays correctly.
- Add a regression test in each crate that renders its emails and checks the logo is 54 × 36.
- Record the PNG's size and display size in `crates/email_formatting/README.md` so a future resize keeps the ratio.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-21231c1d-cb66-479b-a1b5-b84b60907401?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-21231c1d-cb66-479b-a1b5-b84b60907401&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
