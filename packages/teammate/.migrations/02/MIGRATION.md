---
number: 2
title: Check the template's shape, not its starting values
why: The template test snapshotted the starter's charter, so bun run check failed whenever the charter or the standing instructions changed.
owner_message: >-
  I replaced my template test, which compared my charter with the starter's
  word for word, with one that checks its shape. My checks passed only until
  my standing instructions or Macro's charter changed.
touches: [test/template.test.ts, test/__snapshots__/template.test.ts.snap]
ask_owner: false
reversible: true
---

Replace `test/template.test.ts` with the starter's current version, which
checks that the screen parses and that the charter is Macro's base, then the
principles, then `AGENT.md`'s standing instructions, and delete its snapshot,
`test/__snapshots__/template.test.ts.snap`. A test that no longer snapshots
the charter (already this one, or one you rewrote) is left as it is.
