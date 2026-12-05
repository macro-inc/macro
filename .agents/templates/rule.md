---
description: "<One sentence: the rule, stated as the outcome.>"
paths:
  - "<narrow glob where an agent editing these files needs this rule>"
globs: "<same globs, comma-separated, for Cursor>"
alwaysApply: false
---

<!-- Quote description and globs: a leading `*` or a `: ` breaks YAML.
     Keep paths and globs identical and as narrow as possible; omit paths and
     set alwaysApply: true only for rules every session needs.
     Hard CI caps (`checks/checks/python/agents_md_guardrails.py`): <= 60 lines
     and <= 4,000 bytes per rule, <= 25,000 bytes total across blanket/global
     rules. Move deep reference catalogs to docs/ and enforce mechanical checks
     in rules/ast-grep/ or checks/. -->

# <Rule as an imperative title>

<Why: the failure this prevents, in one or two sentences.>

- <What to do. Name the existing helper or pattern to reuse.>
- <What not to do.>

Check: <How to verify compliance, for the review skill.>
