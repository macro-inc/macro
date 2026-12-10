---
pr: 751
title: "fix(observability): the GitHub mirror's rulesets restrict deletion too; the deploy key bypasses it"
date: 2026-12-10
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "postmortems/2026/2026-12-10-pr751-the-github-mirror-s-rulesets-restrict-deletion-too-the-deploy-key-bypasses-it.md"
severity: internal
source: written
---

# fix(observability): the GitHub mirror's rulesets restrict deletion too; the deploy key bypasses it

[#751](https://github.com/macro-inc/macro-internal/pull/751).

## Symptom

The mirror docs (and the live GitHub rulesets) left branch and tag deletion unrestricted on the read-only GitHub mirror, so a person with write access could delete refs there.

## Root cause

A deletion refused during setup was read as the ruleset's deletion rule ignoring the deploy-key bypass. The refusal came from the old classic branch protection, which allows no deploy key, and was not retested once that protection was removed.

## Fix

The rulesets restrict deletion again with the deploy key as bypass, and the README says so, with the other steps found during setup.

## How it was found

An adversarial review of the mirror setup asked for the retest.

## Prevention

The README's check step now includes a deletion on both sides: pruned by the mirror, refused for a person.

## Prior art

None found.
