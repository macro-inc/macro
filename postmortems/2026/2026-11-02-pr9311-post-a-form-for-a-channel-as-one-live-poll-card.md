---
pr: 9311
title: "fix(prompt): post a form for a channel as one live poll card"
date: 2026-11-02
area: "prompt"
crates:
  - "prompt"
paths:
  - "crates/prompt/AGENTS.md"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "docs/agent-guide/forms.md"
severity: user-facing
source: enriched
---

# fix(prompt): post a form for a channel as one live poll card

[#9311](https://github.com/macro-inc/macro/pull/9311), merged 2026-11-02.

## Symptom

An agent asked to post a channel poll created a generic form and sent a bare link, then posted a correction separately.

## Root cause

The common mention prompt did not explain the form settings or card format for a channel poll.

## Fix

`crates/prompt/src/mentions.rs` gives channel poll instructions and directs the agent to post a single live form card. The card uses the existing channel reference flow to grant view access.

## How it was found

The PR records a channel poll request followed by a bare form link and a second corrective message.

## Prevention

`crates/prompt/src/lib.rs` checks poll guidance in every in-app agent prompt.

## Prior art

None found.
