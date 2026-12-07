---
pr: 14529
title: "fix(agents): start agents on bypass when their machine allows it"
date: 2026-12-07
area: "agents"
crates:
  - "bots_core"
  - "web"
  - "docs"
paths:
  - "crates/ai/cloud_agents/bots/core/src/service.rs"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/docs/AI/bring-your-own.mdx"
  - "crates/ai/teammates/macrod/README.md"
severity: user-facing
source: written
---

# fix(agents): start agents on bypass when their machine allows it

[#14529](https://github.com/macro-inc/macro/pull/14529).

## Symptom

A user checked **Allow bypassing permission requests** while pairing their
machine, created an agent on it, and still got an approval card for its tool
calls.

## Root cause

Bypass takes two settings: the machine's ceiling (`allow_permission_bypass`)
and the agent's own **Permission requests** choice
(`resolve_permission_policy` in `crates/ai/sessions/agent_harness/core/src/model.rs`).
Only agents on a Macro computer started on **Always bypass**: `create_agent`
defaulted the choice only when `facts.on_computer`, and the agent form's
default read `selectedHarness()?.computer`, then reset the choice to prompt on
every machine change. Agents on a user's own machine therefore started on
**Always prompt** whatever the machine allowed, behind a setting under
**Advanced**.

## Fix

A new agent on any machine that allows bypass starts on **Always bypass**, in
the form and in `create_agent` (an explicit `autoAcceptPermissions` still
wins). Changing the machine while creating an agent follows the new
machine's default instead of forcing prompt; editing an agent keeps its stored
choice. The ceiling is unchanged: a machine that does not allow bypass still
refuses it, at create time and at every turn. Existing agents are not
backfilled, since a stored `false` can't be told from a deliberate **Always
prompt**. The API doc for `CreateAgentRequest`, the customer docs, the agent
guide and the macrod README say so.

## How it was found

A user report, traced by code reading from the pairing checkbox to the policy
resolution. The reporter's stored rows and session trace were not read:
production data is off limits to the fix.

## Prevention

`new_agent_bypasses_on_any_machine_that_allows_it_unless_it_chose` covers the
server default; the Agents form test now checks the default follows each
picked machine.

## Prior art

- #14289 (`2026-12-06-pr14289-say-bypass-applies-only-to-agents-set-to-always-bypass.md`):
  the same symptom, fixed with copy only; the default stayed prompt.
- #6194 introduced the two-key model; this keeps the ceiling enforced.
- #8985 kept "Suggested" from selecting bypass; this changes that default only
  where the machine's owner already opted in.
