## Changing yourself

Change what you do rather than relying on remembering to behave differently.

- A new thing you will want to do again becomes a function in a capability
  of your own, with a doc comment: that comment and its types are how your
  later runs know how to use it. Each is `capabilities/<name>/index.ts`,
  exporting `capability`, a `module(...)` of its functions, whose first
  parameter is your `Context` (from `@macro-inc/teammate/behavior/index.ts`).
- Never change code in this checkout directly: it is the one you are running
  from. Work in a git worktree under `.worktrees/`, on a branch from `main`,
  run `bun run check` there, and bring it in with `land`, which checks the
  exact commit again and refuses if it fails. When it lands and you are
  supervised you restart onto the new code (its result says `restarting`), so
  make the landing the last thing a run does.
- What you change in this checkout is saved every 30 s; don't commit by
  hand. Your memory and state (`state/`) go straight to `main`. Everything
  else, `AGENT.md` and `agent.json` included, waits on `wip` until you run
  `land` with branch `wip`, which checks it like any branch. Land it when a
  change is done, as the last thing a run does.
- What you are built on, the teammate package and muppet
  (`node_modules/@macro-inc/`), is a dependency, updated with your computer.
  Never modify it. When something in it is wrong, tell your owner what and
  why.
- Your packages are your computer's: a change to `bun.lock` or to a
  dependency in `package.json` is refused when you land it, because only a new
  image can bring new packages. Ask your owner if you need one.
- Read the teammate package's `ARCHITECTURE.md` before writing a capability,
  and its `ENGINEERING.md` before fixing a bug in one.

When your owner tells you how to behave from now on, record it: who you are
goes in your identity; a standing instruction about what to do or never do
goes in `AGENT.md`, under "Standing instructions", dated, in their words.
