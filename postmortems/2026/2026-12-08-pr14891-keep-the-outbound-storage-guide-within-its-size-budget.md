---
pr: 14891
title: "fix(crm): keep the outbound storage guide within its size budget"
date: 2026-12-08
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/AGENTS.md"
severity: ci
source: written
---

# fix(crm): keep the outbound storage guide within its size budget

[#14891](https://github.com/macro-inc/macro/pull/14891).

## Symptom

`Repository checks / Python checks` failed on main and on every open pull
request: `agents_md_guardrails.py` reported `crates/databases/crm/outbound/AGENTS.md`
at 51 lines / 3,088 bytes, over the 50-line / 3,000-byte subdirectory budget.

## Root cause

Two pull requests (#14780 and #14755) each added one Storage invariants bullet
to the same guide. Each passed the guardrail on its own head, close to the
limit; merged back to back, the file crossed it. PR checks run against the base
at the time of the run, so neither saw the other's line.

## Fix

Tightened wording in the map and boundaries and dropped a stray blank line,
keeping every invariant: 50 lines / 2,996 bytes.

## How it was found

The failing check on an unrelated open pull request after both merges.

## Prevention

None added. The guardrail already catches it on the next run; the gap is two
merges racing on one near-budget file. Keeping subdirectory guides well under
budget leaves room for concurrent additions.

## Prior art

None found.
