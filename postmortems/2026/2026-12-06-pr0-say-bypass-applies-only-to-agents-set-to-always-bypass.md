---
pr: 0
title: "fix(macrod): say bypass applies only to agents set to Always bypass"
date: 2026-12-06
area: "macrod"
crates:
  - "coding_agent_worker"
  - "docs"
paths:
  - "apps/docs/AI/bring-your-own.mdx"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/tui/ui/pages/config.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/config/test.rs"
severity: user-facing
source: written
---

# fix(macrod): say bypass applies only to agents set to Always bypass

[#0](https://github.com/macro-inc/macro/pull/0).

## Symptom

A user turned on **Don't ask before acting** for their machine and still got
an approval card for every edit their agent made. macrod's Config tab said
"Permission bypass: On · agents run commands and edit files without
approval", and the customer docs never mentioned the agent's own setting.

## Root cause

Bypass needs two settings: the machine's ceiling and the agent's
**Permission requests** choice (`resolve_permission_policy` in
`crates/agent_harness/src/domain/model.rs`). Agents on a user's machine start
on **Always prompt**. The Config text from #9156 described the machine
ceiling as if it were the policy every agent gets, and
`apps/docs/AI/bring-your-own.mdx` covered only the machine setting, under a
label the web no longer shows.

## Fix

The Config row now reads "On · agents set to Always bypass act without
approval". The docs page gains a "Let an agent act without asking" section
with both steps, a troubleshooting entry for an agent that keeps asking, and
the current label and owner for the machine setting. The macrod README says
the same. No behavior changed.

## How it was found

A user question, reproduced on a local stack with Hermes over ACP: with the
machine allowing bypass, the agent on Always prompt showed a card; switched to
Always bypass, the next turn was approved without one.

## Prevention

The Config screen test now asserts the full new sentence, so text that drops
"agents set to Always bypass" fails it. No check ties customer docs to web
labels; the docs section names each control by its current label.

## Prior art

None found. Searched `postmortems/` and merged PRs for "permission bypass",
`allow_permission_bypass`, "always bypass", `auto_accept_permissions`, and
"don't ask before acting".
