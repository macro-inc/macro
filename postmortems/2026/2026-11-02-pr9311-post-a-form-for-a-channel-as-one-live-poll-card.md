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
source: backfilled
---

# fix(prompt): post a form for a channel as one live poll card

[#9311](https://github.com/macro-inc/macro/pull/9311), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Asked to make a poll in a channel, the Macro agent built a general form,
posted it as a bare `form:` link, and when corrected sent a second message
and deleted the first. Nothing in its instructions said that a form meant
for a channel is a poll, or how the app posts one.

Macro tasks:
- MACRO-4511

## Fix

Everything needed already exists; the agent just was not told about it.

```
CreateForm (one required select question)        SDK: Form.create +
SetFormAccess (status open, tallyVisible true)        replaceLayout + update
            │
            ▼
channel reply / SendChannelMessage / channel.send:
<m-document-card>{"documentId":…,"blockName":"form",
                  "previewData":{"poll":{"optionCount":N}}}</m-document-card>
            │
            ▼
lexical-service /mentions → form reference → channel gets View
web renders the live poll card (same card `/poll` posts)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
