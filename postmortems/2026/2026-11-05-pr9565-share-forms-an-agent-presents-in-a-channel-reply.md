---
pr: 9565
title: "fix(forms): share forms an agent presents in a channel reply"
date: 2026-11-05
area: "forms"
crates:
  - "docs"
  - "forms"
  - "lexical-core"
  - "models_forms"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/set-form-access.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/forms/src/inbound/toolset/set_form_access.rs"
  - "crates/models_forms/src/form.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/forms.md"
  - "packages/lexical-core/tests/channel-mentions.test.ts"
  - "packages/lexical-core/utils/mentions.ts"
severity: user-facing
source: backfilled
---

# fix(forms): share forms an agent presents in a channel reply

[#9565](https://github.com/macro-inc/macro/pull/9565), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

In a support channel, the Macro agent built a form for a Macro teammate and showed it only as a card in its reply's steps (`m-agent-activity`, a Present view card), plus a plain respondent URL. Channel mention extraction skipped agent activity cards. Channel delivery therefore saw only the agent-session mention: in prod spans, `share_agent_creations` ran with `items=1, created=0` and the recheck gave up. The form was never shared with the channel, so everyone else in it, the external customer included, got access denied. The agent then said a members-only form needs a public audience for "people outside Macro". That is wrong: channel members are signed-in users the form is shared with.

## Fix

- `packages/lexical-core/utils/mentions.ts`: forms in agent activity view cards, including cards inside nested containers, now count as channel references. Channel delivery then shares the agent's own creation, the same way it already shares a posted form card. The existing created-by-this-bot-for-this-request bound still applies.
- `Audience` docs, which reach the AI tools' schema, and the `SetFormAccess` description now say that a members-only form admits everyone in the channels it is shared with, people outside the team included. Public is only needed for people without a Macro account.
- Forms and channels agent guides updated.

MACRO-4707

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/channel-mentions.test.ts`

## Prior art

_not recorded_
