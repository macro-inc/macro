---
number: 4
title: Bring the starter's README, AGENTS.md and MIGRATIONS.md up to date
why: Since migration 3, a teammate can change its own face, name, role and call voice, a setting change commits itself, a migration that waits on uncommitted files says which, and Macro tells the owner about a migration the agent decided itself; the starter's README, AGENTS.md and MIGRATIONS.md now say so.
owner_message: >-
  I brought my README, AGENTS.md and MIGRATIONS.md up to date with Macro's
  current versions where I hadn't changed them myself. They now mention
  that I can change my own face, name, role and call voice, where my
  settings and voice are kept, and how changes like this one reach
  you. Files I had edited are as they were.
touches:
  - AGENTS.md
  - CLAUDE.md
  - MIGRATIONS.md
  - README.md
ask_owner: false
reversible: true
---

`AGENTS.md`, `CLAUDE.md`, `MIGRATIONS.md` and `README.md` take the
starter's current text, but only when yours is exactly a text the starter
seeded since it became a thin repository over `@macro-inc/teammate`,
including the text migration 3 wrote. What changed:

- `README.md`: the `profile` area (your own face, name, role and call
  voice) and the `settings` area in "What it can do"; changing your voice
  mid-call under `calls`; `config/behavior.json` and `config/voice.json` in
  "Layout"; `@macro-inc/agent-portrait` among the packages the image
  places.
- `AGENTS.md` (and a `CLAUDE.md` that is a copy of it rather than a link):
  `config/behavior.json`, which `setMySetting` commits, and
  `config/voice.json`, which Macro commits when you change your voice.
- `MIGRATIONS.md`: a migration you decide yourself is DMed to your owner
  by Macro (its owner message, or your reason to decline), and an apply
  that finds uncommitted changes in what it touches answers
  `refused: 'uncommitted-changes'` with those files, and records nothing.

A file you edited is left as it is: to compare it, stage this migration
(`stageMigration`) and read the file's `current` text in `main.ts`'s
`starter` table. Nothing is added: a starter file your repository doesn't
have stays absent.
