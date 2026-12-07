---
number: 3
title: Bring the starter's files up to date, and move the call greeting into the settings
why: Files the starter seeded have changed since this brain was made (its README, AGENTS.md and tests), two of them were retired with the old guard hook, and greetOnJoin moved from config/calls.json into config/behavior.json.
owner_message: >-
  I brought the files I started with up to date with Macro's current
  versions where I hadn't changed them myself, removed two that no longer
  do anything, and moved my "greet when I join a call" setting into my
  settings file. Files I had edited are as they were.
touches:
  - .gitignore
  - AGENTS.md
  - CLAUDE.md
  - README.md
  - tsconfig.json
  - test/mailbox.test.ts
  - test/subprocess.test.ts
  - bin/guard-hook
  - test/guard-hook.test.ts
  - config/calls.json
  - config/behavior.json
ask_owner: false
reversible: true
---

Three changes, each only where your repository still has what Macro put
there:

1. **Starter files.** `.gitignore`, `AGENTS.md`, `CLAUDE.md`, `README.md`,
   `tsconfig.json`, `test/mailbox.test.ts` and `test/subprocess.test.ts` take
   the starter's current text, but only when yours is exactly a text the
   starter seeded since it became a thin repository over
   `@macro-inc/teammate`. The README now says how library patches
   (`patches/`) are laid over the image's packages at boot; `AGENTS.md` and
   the tests follow the runtime as it is now. A file you edited is left as
   it is: to compare it, stage this migration (`stageMigration`) and read the
   file's `current` text in `main.ts`'s `starter` table.
2. **Retired files.** `bin/guard-hook` and `test/guard-hook.test.ts` belonged
   to the Claude Code hooks the Pi brain replaced; they are removed when
   they are still as seeded. Edited copies stay.
3. **The call greeting.** `greetOnJoin` was kept in `config/calls.json`
   before the settings registry; it moves into `config/behavior.json`
   (created if you have none, other settings kept), and `config/calls.json`
   goes. If `config/behavior.json` already sets `greetOnJoin`, that value
   wins and the old file just goes. A `config/calls.json` holding anything
   else, or a `config/behavior.json` that isn't a JSON object, is left.

Nothing is added: a starter file your repository doesn't have (you may have
removed it) stays absent. `package.json` is the image's to manage and isn't
touched, and `test/template.test.ts` is migration 2's.
