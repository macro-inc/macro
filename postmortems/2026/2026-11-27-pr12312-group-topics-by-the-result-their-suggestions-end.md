---
pr: 12312
title: "fix(suggestions): group topics by the result their suggestions end at"
date: 2026-11-27
area: "suggestions"
crates:
  - "sdk"
  - "suggestions"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/topic.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "crates/suggestions/AGENTS.md"
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/topic.rs"
  - "docs/agent-guide/home.md"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
  - "packages/sdk/src/entities/suggestions/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(suggestions): group topics by the result their suggestions end at

[#12312](https://github.com/macro-inc/macro/pull/12312), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

Topics on the For you page grouped suggestions by the vendor they mention:
on a real feed every run made one topic per AI vendor, putting unrelated
work side by side, and missed the groups a person would name: a set of
reported findings to close, and moving off models two vendors retire. The
generation brief told the session a topic is "one thing" a suggestion moves
forward and listed a customer and a vendor among such things; the SDK docs a
session reads for `nameTopic` and the topic types taught the same
(`customer:northwind`, "such as a customer"). Now a topic is the result its
suggestions end at.

## Fix

A topic is now the result its suggestions end at, not what they share:

```
suggestion ──▶ its own step (send this reply, fix this bug)
                    │ what is it for?
                    ▼
               nearest result the user is working toward
               (close every reported finding, move off a retired model)
                    │ two or more suggestions end here?
                    ▼
               topic            otherwise: no topic
```

A shared sender, company, vendor or kind of work neither makes nor rules out
a topic. Topics from earlier nights pass the same test one row at a time: a
row that doesn't end at its topic's result moves to the topic of the result
it does end at, or to none, and the rest keep the key. A topic whose key
stands for no result (a vendor, a sender) loses every open row, and its key
is not used again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
