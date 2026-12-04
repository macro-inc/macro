---
pr: 8823
title: "fix(email): cut Outlook replies at the horizontal rule"
date: 2026-10-26
area: "email"
crates:
  - "email_utils"
paths:
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_replyless/constants.rs"
  - "crates/email_utils/src/body_replyless/html_parser.rs"
  - "crates/email_utils/src/body_replyless/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): cut Outlook replies at the horizontal rule

[#8823](https://github.com/macro-inc/macro/pull/8823), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Eric's Oct 26 reply in "Macro 54 W 21 Renewal" kept the previous message under the horizontal rule. Outlook mobile separates that quote with a plain `<hr>` and `div#divRplyFwdMsg`. Reply stripping matched a later nested `border-top` "From:" header, so the quoted thread above that nested header stayed in the body.

## Fix

```
new reply + signature
<hr>                         cut here
div#divRplyFwdMsg            From / Sent / To / Subject
quoted message
  border-top From:           old cut (nested quote)
```

The rule is the splitter when it sits immediately above `div#divRplyFwdMsg`. Outlook sometimes wraps that rule in a centering div; that wrapper is the cut too. Plaintext cuts at a line of underscores followed by `From:`. `body_replyless` is computed when a message is read, so stored mail picks this up without a resync. The thread view then hides that quote behind "Show quoted text".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
